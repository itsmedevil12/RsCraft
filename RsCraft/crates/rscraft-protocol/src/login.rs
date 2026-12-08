//! Offline-mode login (no encryption, no Mojang session server).

use std::io::{Read, Write};

use crate::conn::Connection;
use crate::error::ProtocolError;
use crate::packet::{ClientboundLogin, Handshake, LoginStart, LoginSuccess, MAX_USERNAME_CHARS};

/// Send Handshake(next=login) and Login Start, then process Set Compression and
/// return Login Success.
///
/// An Encryption Request means the server is online-mode; that is reported as
/// [`ProtocolError::OnlineMode`] instead of attempting authentication.
pub fn login_offline<S: Read + Write>(
    connection: &mut Connection<S>,
    host: &str,
    port: u16,
    username: &str,
) -> Result<LoginSuccess, ProtocolError> {
    let chars = username.chars().count();
    if chars == 0 || chars > MAX_USERNAME_CHARS {
        return Err(ProtocolError::Login(format!(
            "username must be 1..={MAX_USERNAME_CHARS} characters, got {chars}"
        )));
    }
    if username.chars().any(char::is_control) {
        return Err(ProtocolError::Login(
            "username contains control characters".to_owned(),
        ));
    }

    connection.send(&Handshake::login(host, port))?;
    connection.send(&LoginStart {
        username: username.to_owned(),
    })?;

    // A login should take one or two packets. The bound stops a server that
    // keeps sending irrelevant packets forever.
    for _ in 0..64 {
        match ClientboundLogin::decode(connection.read_raw()?)? {
            ClientboundLogin::SetCompression(set) => {
                connection.set_compression_threshold(set.threshold);
            }
            ClientboundLogin::Success(success) => return Ok(success),
            ClientboundLogin::Disconnect(disconnect) => {
                return Err(ProtocolError::Login(disconnect.reason));
            }
            ClientboundLogin::EncryptionRequest(_) => return Err(ProtocolError::OnlineMode),
            ClientboundLogin::Unknown(_) => continue,
        }
    }
    Err(ProtocolError::Login(
        "server did not send Login Success".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{Compression, encode_packet};
    use crate::packet::{EncryptionRequest, LoginDisconnect, LoginSuccess, Packet, SetCompression};
    use std::io::Cursor;

    /// A scripted server: reads are served from a preloaded response stream and
    /// writes are captured so the test can check what the client sent.
    struct ScriptedServer {
        to_client: Cursor<Vec<u8>>,
        written: Vec<u8>,
    }

    impl Read for ScriptedServer {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.to_client.read(buf)
        }
    }

    impl Write for ScriptedServer {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.written.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn frame(packet: &crate::frame::RawPacket, compression: Compression) -> Vec<u8> {
        encode_packet(packet, compression).unwrap()
    }

    #[test]
    fn login_success_with_compression_change() {
        let mut responses = frame(
            &SetCompression { threshold: 256 }.to_raw().unwrap(),
            Compression::Disabled,
        );
        responses.extend(frame(
            &LoginSuccess {
                uuid: "00000000-0000-0000-0000-000000000000".to_owned(),
                username: "RsCraft".to_owned(),
            }
            .to_raw()
            .unwrap(),
            Compression::Enabled { threshold: 256 },
        ));
        let mut server = ScriptedServer {
            to_client: Cursor::new(responses),
            written: Vec::new(),
        };
        let mut connection = Connection::new(&mut server);
        let success = login_offline(&mut connection, "localhost", 25565, "RsCraft").unwrap();
        assert_eq!(success.username, "RsCraft");
        assert_eq!(connection.compression().threshold(), Some(256));
        assert!(!server.written.is_empty());
    }

    #[test]
    fn online_mode_is_detected() {
        let responses = frame(
            &EncryptionRequest {
                server_id: String::new(),
                public_key: vec![1, 2, 3],
                verify_token: vec![4, 5, 6],
            }
            .to_raw()
            .unwrap(),
            Compression::Disabled,
        );
        let mut server = ScriptedServer {
            to_client: Cursor::new(responses),
            written: Vec::new(),
        };
        let mut connection = Connection::new(&mut server);
        assert!(matches!(
            login_offline(&mut connection, "localhost", 25565, "RsCraft"),
            Err(ProtocolError::OnlineMode)
        ));
    }

    #[test]
    fn login_disconnect_reason_is_returned() {
        let responses = frame(
            &LoginDisconnect {
                reason: r#"{"text":"nope"}"#.to_owned(),
            }
            .to_raw()
            .unwrap(),
            Compression::Disabled,
        );
        let mut server = ScriptedServer {
            to_client: Cursor::new(responses),
            written: Vec::new(),
        };
        let mut connection = Connection::new(&mut server);
        let err = login_offline(&mut connection, "localhost", 25565, "RsCraft").unwrap_err();
        assert!(err.to_string().contains("nope"), "{err}");
    }

    #[test]
    fn empty_and_too_long_usernames_are_rejected_before_sending() {
        let mut server = ScriptedServer {
            to_client: Cursor::new(Vec::new()),
            written: Vec::new(),
        };
        let mut connection = Connection::new(&mut server);
        assert!(login_offline(&mut connection, "h", 1, "").is_err());
        assert!(login_offline(&mut connection, "h", 1, "0123456789abcdefg").is_err());
        assert!(server.written.is_empty());
    }
}
