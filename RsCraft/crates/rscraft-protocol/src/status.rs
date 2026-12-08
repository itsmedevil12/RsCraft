//! Status-list ping (server list "multiplayer" screen) for protocol 47.

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use crate::conn::Connection;
use crate::error::ProtocolError;
use crate::packet::{ClientboundStatus, Handshake, Ping, StatusRequest};

/// The JSON the server returned and the ping round-trip time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusPing {
    pub json: String,
    pub latency: Duration,
}

/// Perform handshake(next=status) → request → response → ping → pong.
///
/// Compression is never negotiated in the status state, so this always reads
/// uncompressed frames. At most 16 packets are consumed looking for the
/// response and for the matching pong.
pub fn status_ping<S: Read + Write>(
    stream: &mut S,
    host: &str,
    port: u16,
) -> Result<StatusPing, ProtocolError> {
    // A nonce derived from the clock is enough to match a pong to this ping.
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as i64)
        .unwrap_or(0x5A17_2024);
    status_ping_with_nonce(stream, host, port, nonce)
}

/// Same as [`status_ping`] with a caller-supplied nonce, for deterministic
/// tests and for callers that want their own ping payload.
pub fn status_ping_with_nonce<S: Read + Write>(
    stream: &mut S,
    host: &str,
    port: u16,
    nonce: i64,
) -> Result<StatusPing, ProtocolError> {
    let mut connection = Connection::new(stream);
    connection.send(&Handshake::status(host, port))?;
    connection.send(&StatusRequest)?;

    let mut json = None;
    for _ in 0..16 {
        match ClientboundStatus::decode(connection.read_raw()?)? {
            ClientboundStatus::Response(response) => {
                json = Some(response.json);
                break;
            }
            ClientboundStatus::Pong(_) | ClientboundStatus::Unknown(_) => continue,
        }
    }
    let json = json.ok_or_else(|| {
        ProtocolError::Malformed("status exchange did not return a Response packet".to_owned())
    })?;

    let started = Instant::now();
    connection.send(&Ping { payload: nonce })?;

    for _ in 0..16 {
        match ClientboundStatus::decode(connection.read_raw()?)? {
            ClientboundStatus::Pong(pong) => {
                let latency = started.elapsed();
                if pong.payload != nonce {
                    return Err(ProtocolError::Malformed(format!(
                        "pong payload {} does not match ping nonce {nonce}",
                        pong.payload
                    )));
                }
                return Ok(StatusPing { json, latency });
            }
            ClientboundStatus::Response(_) | ClientboundStatus::Unknown(_) => continue,
        }
    }
    Err(ProtocolError::Malformed(
        "status exchange did not return a Pong packet".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{Compression, RawPacket, encode_packet};
    use crate::packet::{Packet, Pong, StatusResponse};
    use std::io::Cursor;

    /// A scripted server: reads (clientbound packets) come from `to_client`,
    /// and writes are captured so the test can check the client sent its
    /// handshake, request and ping.
    struct FakeServer {
        to_client: Cursor<Vec<u8>>,
        written: Vec<u8>,
    }

    impl Read for FakeServer {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.to_client.read(buf)
        }
    }

    impl Write for FakeServer {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.written.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn frame(packet: &RawPacket) -> Vec<u8> {
        encode_packet(packet, Compression::Disabled).unwrap()
    }

    #[test]
    fn status_ping_parses_response_and_matches_pong() {
        let json = r#"{"description":{"text":"local"}}"#.to_owned();
        let nonce = 0x0123_4567_89AB_CDEF_i64;
        let mut responses = frame(&StatusResponse { json: json.clone() }.to_raw().unwrap());
        responses.extend(frame(&Pong { payload: nonce }.to_raw().unwrap()));

        let mut server = FakeServer {
            to_client: Cursor::new(responses),
            written: Vec::new(),
        };
        let result = status_ping_with_nonce(&mut server, "localhost", 25565, nonce).unwrap();
        assert_eq!(result.json, json);
        // Handshake + request + ping were sent.
        assert!(server.written.len() > 10);
    }

    #[test]
    fn wrong_pong_payload_is_an_error() {
        let mut responses = frame(
            &StatusResponse {
                json: "{}".to_owned(),
            }
            .to_raw()
            .unwrap(),
        );
        responses.extend(frame(&Pong { payload: 0 }.to_raw().unwrap()));
        let mut server = FakeServer {
            to_client: Cursor::new(responses),
            written: Vec::new(),
        };
        let err = status_ping_with_nonce(&mut server, "localhost", 25565, 99).unwrap_err();
        assert!(matches!(err, ProtocolError::Malformed(_)), "{err}");
    }
}
