//! One error type for the whole crate.
//!
//! Every failure a caller can do something about is named: a missing asset, a
//! hash that did not match, a model that points at a texture that does not
//! exist. Nothing here panics on bad input.

use std::fmt;

/// What went wrong.
#[derive(Debug)]
pub enum Error {
    /// Reading or writing a file on disk.
    Io(std::io::Error),
    /// Talking to Mojang (or any other HTTP endpoint).
    Http(String),
    /// A JSON document did not have the shape the format requires.
    Json(String),
    /// The client jar could not be read as a ZIP archive.
    Jar(String),
    /// A PNG could not be decoded.
    Png(String),
    /// A file's SHA1 did not equal the expected one. Never accepted silently.
    Sha1Mismatch { expected: String, actual: String },
    /// A model, blockstate or texture is malformed or references something
    /// that does not exist.
    Asset(String),
    /// A downloaded body was larger than the crate is willing to buffer.
    TooLarge { url: String, limit: u64 },
    /// The requested version is not in Mojang's manifest.
    VersionNotFound(String),
    /// The atlas cannot be laid out (for example, no sprites).
    Atlas(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "io error: {e}"),
            Error::Http(m) => write!(f, "http error: {m}"),
            Error::Json(m) => write!(f, "json error: {m}"),
            Error::Jar(m) => write!(f, "jar error: {m}"),
            Error::Png(m) => write!(f, "png error: {m}"),
            Error::Sha1Mismatch { expected, actual } => {
                write!(f, "sha1 mismatch: expected {expected}, got {actual}")
            }
            Error::Asset(m) => write!(f, "asset error: {m}"),
            Error::TooLarge { url, limit } => {
                write!(f, "response from {url} is larger than {limit} bytes")
            }
            Error::VersionNotFound(v) => write!(f, "version {v} is not in Mojang's manifest"),
            Error::Atlas(m) => write!(f, "atlas error: {m}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e.to_string())
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        Error::Jar(e.to_string())
    }
}

impl From<png::DecodingError> for Error {
    fn from(e: png::DecodingError) -> Self {
        Error::Png(e.to_string())
    }
}

/// The crate's result alias.
pub type Result<T> = std::result::Result<T, Error>;
