//! A synchronously framed connection over any `Read + Write` transport.
//!
//! Most users can use [`Connection::new`] on a `TcpStream`, then
//! [`crate::login::login_offline`], then [`Connection::read_raw`] in a join
//! loop. Tests use the same type over a `Cursor<Vec<u8>>`.

use std::io::{Read, Write};

use crate::error::ProtocolError;
use crate::frame::{self, Compression, RawPacket};
use crate::packet::Packet;

pub struct Connection<S> {
    stream: S,
    compression: Compression,
}

impl<S> Connection<S> {
    pub fn new(stream: S) -> Self {
        Self {
            stream,
            compression: Compression::Disabled,
        }
    }

    pub fn compression(&self) -> Compression {
        self.compression
    }

    pub fn stream(&self) -> &S {
        &self.stream
    }

    pub fn stream_mut(&mut self) -> &mut S {
        &mut self.stream
    }

    pub fn into_inner(self) -> S {
        self.stream
    }

    /// Update compression after receiving Set Compression. Negative thresholds
    /// disable compression.
    pub fn set_compression_threshold(&mut self, threshold: i32) {
        self.compression = Compression::from_threshold(threshold);
    }
}

impl<S: Read + Write> Connection<S> {
    pub fn send_raw(&mut self, packet: &RawPacket) -> Result<(), ProtocolError> {
        frame::write_packet(&mut self.stream, packet, self.compression)
    }

    pub fn send<P: Packet>(&mut self, packet: &P) -> Result<(), ProtocolError> {
        self.send_raw(&packet.to_raw()?)
    }

    pub fn read_raw(&mut self) -> Result<RawPacket, ProtocolError> {
        frame::read_packet(&mut self.stream, self.compression)
    }

    /// Read and type-check one packet.
    pub fn read<P: Packet>(&mut self) -> Result<P, ProtocolError> {
        let raw = self.read_raw()?;
        P::from_raw(&raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::{KeepAlive, Ping};
    use std::io::Cursor;

    #[test]
    fn connection_round_trips_through_a_cursor() {
        let packet = KeepAlive { id: 99 };
        let frame = frame::encode_packet(&packet.to_raw().unwrap(), Compression::Disabled).unwrap();
        let mut connection = Connection::new(Cursor::new(frame));
        assert_eq!(connection.read::<KeepAlive>().unwrap(), packet);
    }

    #[test]
    fn compression_state_is_applied_on_write() {
        let packet = KeepAlive { id: 1 };
        let mut buffer = Cursor::new(Vec::new());
        let mut connection = Connection::new(&mut buffer);
        connection.set_compression_threshold(1);
        connection.send(&packet).unwrap();

        let mut read_side = Cursor::new(buffer.into_inner());
        let mut reader = Connection::new(&mut read_side);
        reader.set_compression_threshold(1);
        assert_eq!(reader.read::<KeepAlive>().unwrap(), packet);
    }

    #[test]
    fn wrong_packet_type_is_an_error() {
        let frame = frame::encode_packet(
            &Ping { payload: 1 }.to_raw().unwrap(),
            Compression::Disabled,
        )
        .unwrap();
        let mut connection = Connection::new(Cursor::new(frame));
        assert!(matches!(
            connection.read::<KeepAlive>(),
            Err(ProtocolError::BadPacketId { .. })
        ));
    }
}
