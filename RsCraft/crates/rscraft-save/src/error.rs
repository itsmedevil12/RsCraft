//! Error type shared by every part of `rscraft-save`.
//!
//! The crate never panics on malformed input: corrupt NBT, truncated region
//! files and unknown compression schemes are all surfaced as [`Error`] values so
//! callers can skip a single bad chunk without losing the rest of a world.

use std::fmt;
use std::io;

/// Where an NBT parse failed and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NbtError {
    /// Byte offset into the (decompressed) NBT payload.
    pub offset: usize,
    /// Human readable reason.
    pub message: String,
}

impl NbtError {
    /// Build a new error at `offset`.
    pub fn new(offset: usize, message: impl Into<String>) -> Self {
        Self {
            offset,
            message: message.into(),
        }
    }
}

impl fmt::Display for NbtError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NBT error at offset {}: {}", self.offset, self.message)
    }
}

impl std::error::Error for NbtError {}

/// Any failure while reading or writing a 1.8.9 world file.
#[derive(Debug)]
pub enum Error {
    /// Underlying filesystem error.
    Io(io::Error),
    /// Malformed or unsupported NBT.
    Nbt(NbtError),
    /// The region header or sector table is inconsistent.
    BadRegion(String),
    /// A chunk used a compression id we do not know (1 gzip, 2 zlib, 3 none).
    UnsupportedCompression(u8),
    /// A chunk, section or coordinate was outside the format's limits.
    OutOfRange(String),
    /// Decompressed data did not look like what the caller expected.
    Corrupt(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "i/o error: {e}"),
            Error::Nbt(e) => write!(f, "{e}"),
            Error::BadRegion(m) => write!(f, "bad region file: {m}"),
            Error::UnsupportedCompression(c) => {
                write!(
                    f,
                    "unsupported chunk compression id {c} (expected 1, 2 or 3)"
                )
            }
            Error::OutOfRange(m) => write!(f, "value out of range: {m}"),
            Error::Corrupt(m) => write!(f, "corrupt data: {m}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            Error::Nbt(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<NbtError> for Error {
    fn from(e: NbtError) -> Self {
        Error::Nbt(e)
    }
}

/// Convenience alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;
