//! Big-endian NBT (Named Binary Tag), the serialisation used inside every
//! 1.8.9 chunk, `level.dat` and the region timestamps.
//!
//! The reader is defensive: every length is checked against the bytes that
//! actually remain, the nesting depth is capped, and strings must be valid
//! UTF-8. Malformed input therefore produces an [`NbtError`] instead of a panic
//! or an unbounded allocation.
//!
//! Java writes strings as *modified* UTF-8 (CESU-8 style). Block, biome and
//! level names are ASCII, where modified UTF-8 and plain UTF-8 agree, so this
//! module reads and writes ordinary UTF-8 and rejects invalid sequences.

use crate::error::{Error, NbtError, Result};

/// Maximum nesting depth accepted by the reader.
pub const MAX_DEPTH: usize = 512;

/// The eight bit tags plus End.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum TagType {
    /// Terminator (id 0).
    End = 0,
    /// Signed byte (id 1).
    Byte = 1,
    /// Signed 16-bit (id 2).
    Short = 2,
    /// Signed 32-bit (id 3).
    Int = 3,
    /// Signed 64-bit (id 4).
    Long = 4,
    /// 32-bit float (id 5).
    Float = 5,
    /// 64-bit float (id 6).
    Double = 6,
    /// `i32` length + raw bytes (id 7).
    ByteArray = 7,
    /// `u16` length + UTF-8 (id 8).
    String = 8,
    /// Element type + `i32` count + elements (id 9).
    List = 9,
    /// Named tags terminated by End (id 10).
    Compound = 10,
    /// `i32` count + `i32` elements (id 11).
    IntArray = 11,
}

impl TagType {
    /// Map a raw type byte to a tag type, rejecting ids above 11.
    pub fn from_id(id: u8) -> Option<TagType> {
        use TagType::*;
        Some(match id {
            0 => End,
            1 => Byte,
            2 => Short,
            3 => Int,
            4 => Long,
            5 => Float,
            6 => Double,
            7 => ByteArray,
            8 => String,
            9 => List,
            10 => Compound,
            11 => IntArray,
            _ => return None,
        })
    }

    /// The raw type byte.
    pub fn id(self) -> u8 {
        self as u8
    }
}

/// A single NBT tag.
///
/// Compounds keep their entries in insertion order so a parse → write cycle of
/// untouched data is byte-for-byte stable.
#[derive(Clone, Debug, PartialEq)]
pub enum Tag {
    /// The zero tag; only valid as a list terminator or empty-list type.
    End,
    /// Signed byte.
    Byte(i8),
    /// Signed short.
    Short(i16),
    /// Signed int.
    Int(i32),
    /// Signed long.
    Long(i64),
    /// 32-bit float.
    Float(f32),
    /// 64-bit float.
    Double(f64),
    /// Raw byte payload.
    ByteArray(Vec<u8>),
    /// UTF-8 string.
    String(String),
    /// Homogeneous list of tags.
    List(Vec<Tag>),
    /// Ordered list of named tags.
    Compound(Vec<(String, Tag)>),
    /// Array of `i32`.
    IntArray(Vec<i32>),
}

impl Tag {
    /// The tag type for this value.
    pub fn kind(&self) -> TagType {
        match self {
            Tag::End => TagType::End,
            Tag::Byte(_) => TagType::Byte,
            Tag::Short(_) => TagType::Short,
            Tag::Int(_) => TagType::Int,
            Tag::Long(_) => TagType::Long,
            Tag::Float(_) => TagType::Float,
            Tag::Double(_) => TagType::Double,
            Tag::ByteArray(_) => TagType::ByteArray,
            Tag::String(_) => TagType::String,
            Tag::List(_) => TagType::List,
            Tag::Compound(_) => TagType::Compound,
            Tag::IntArray(_) => TagType::IntArray,
        }
    }

    /// Borrow the compound entries, if this is a compound.
    pub fn as_compound(&self) -> Option<&[(String, Tag)]> {
        match self {
            Tag::Compound(c) => Some(c),
            _ => None,
        }
    }

    /// Look up a key in a compound.
    pub fn get(&self, key: &str) -> Option<&Tag> {
        self.as_compound()?
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// Replace an existing key or append it. No-op on non-compounds.
    pub fn insert(&mut self, key: impl Into<String>, value: Tag) -> Option<Tag> {
        let key = key.into();
        match self {
            Tag::Compound(entries) => {
                if let Some(slot) = entries.iter_mut().find(|(k, _)| *k == key) {
                    return Some(std::mem::replace(&mut slot.1, value));
                }
                entries.push((key, value));
                None
            }
            _ => None,
        }
    }

    /// Typed accessor for an `Int`.
    pub fn get_i32(&self, key: &str) -> Option<i32> {
        match self.get(key)? {
            Tag::Int(v) => Some(*v),
            _ => None,
        }
    }

    /// Typed accessor for a `Byte`.
    pub fn get_i8(&self, key: &str) -> Option<i8> {
        match self.get(key)? {
            Tag::Byte(v) => Some(*v),
            _ => None,
        }
    }

    /// Typed accessor for a `Long`, also accepting an `Int`.
    pub fn get_i64(&self, key: &str) -> Option<i64> {
        match self.get(key)? {
            Tag::Long(v) => Some(*v),
            Tag::Int(v) => Some(i64::from(*v)),
            _ => None,
        }
    }

    /// Typed accessor for a `String`.
    pub fn get_str(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Tag::String(s) => Some(s),
            _ => None,
        }
    }

    /// Typed accessor for a `ByteArray`.
    pub fn get_bytes(&self, key: &str) -> Option<&[u8]> {
        match self.get(key)? {
            Tag::ByteArray(b) => Some(b),
            _ => None,
        }
    }

    /// Typed accessor for an `IntArray`.
    pub fn get_ints(&self, key: &str) -> Option<&[i32]> {
        match self.get(key)? {
            Tag::IntArray(a) => Some(a),
            _ => None,
        }
    }

    /// Typed accessor for a `List`.
    pub fn get_list(&self, key: &str) -> Option<&[Tag]> {
        match self.get(key)? {
            Tag::List(items) => Some(items),
            _ => None,
        }
    }
}

/// Parse one named root tag from `data`, returning `(name, tag)`.
///
/// Trailing bytes after the root tag are ignored, which matches how vanilla
/// reads a chunk whose region length was padded.
pub fn from_bytes(data: &[u8]) -> Result<(String, Tag)> {
    let mut r = Reader { data, pos: 0 };
    let (name, tag) = read_named(&mut r, 0)?;
    Ok((name, tag))
}

/// Serialise a named root tag into a fresh buffer.
pub fn to_bytes(name: &str, tag: &Tag) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    write_named(&mut out, name, tag)?;
    Ok(out)
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn err<T>(&self, msg: impl Into<String>) -> Result<T> {
        Err(Error::Nbt(NbtError::new(self.pos, msg)))
    }

    fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    fn need(&self, n: usize) -> Result<()> {
        if self.remaining() < n {
            self.err(format!(
                "need {n} bytes but only {} remain",
                self.remaining()
            ))
        } else {
            Ok(())
        }
    }

    fn u8(&mut self) -> Result<u8> {
        self.need(1)?;
        let v = self.data[self.pos];
        self.pos += 1;
        Ok(v)
    }

    fn i8(&mut self) -> Result<i8> {
        Ok(self.u8()? as i8)
    }

    fn u16(&mut self) -> Result<u16> {
        self.need(2)?;
        let v = u16::from_be_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    fn i16(&mut self) -> Result<i16> {
        Ok(self.u16()? as i16)
    }

    fn i32(&mut self) -> Result<i32> {
        self.need(4)?;
        let b = &self.data[self.pos..self.pos + 4];
        self.pos += 4;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn i64(&mut self) -> Result<i64> {
        self.need(8)?;
        let b = &self.data[self.pos..self.pos + 8];
        self.pos += 8;
        Ok(i64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.i32()? as u32))
    }

    fn f64(&mut self) -> Result<f64> {
        Ok(f64::from_bits(self.i64()? as u64))
    }

    /// Read `len` bytes after a length prefix, with a bounds check.
    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        self.need(len)?;
        let s = &self.data[self.pos..self.pos + len];
        self.pos += len;
        Ok(s)
    }

    /// String: `u16` byte length + UTF-8 payload.
    fn string(&mut self) -> Result<String> {
        let len = self.u16()? as usize;
        let bytes = self.take(len)?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|e| Error::Nbt(NbtError::new(self.pos, format!("invalid UTF-8: {e}"))))
    }
}

/// Read `TAG_<type> <name> <payload>` starting at the reader position.
fn read_named(r: &mut Reader, depth: usize) -> Result<(String, Tag)> {
    if depth > MAX_DEPTH {
        return r.err(format!("nesting deeper than {MAX_DEPTH}"));
    }
    let id = r.u8()?;
    let ty = match TagType::from_id(id) {
        Some(t) if t != TagType::End => t,
        Some(_) => return r.err("root tag is End (no data)"),
        None => return r.err(format!("unknown tag type {id}")),
    };
    let name = r.string()?;
    let tag = read_payload(r, ty, depth)?;
    Ok((name, tag))
}

fn read_payload(r: &mut Reader, ty: TagType, depth: usize) -> Result<Tag> {
    use TagType::*;
    match ty {
        End => Ok(Tag::End),
        Byte => Ok(Tag::Byte(r.i8()?)),
        Short => Ok(Tag::Short(r.i16()?)),
        Int => Ok(Tag::Int(r.i32()?)),
        Long => Ok(Tag::Long(r.i64()?)),
        Float => Ok(Tag::Float(r.f32()?)),
        Double => Ok(Tag::Double(r.f64()?)),
        ByteArray => {
            let len = array_len(r, 1, "byte array")?;
            Ok(Tag::ByteArray(r.take(len)?.to_vec()))
        }
        String => Ok(Tag::String(r.string()?)),
        List => {
            if depth >= MAX_DEPTH {
                return r.err(format!("nesting deeper than {MAX_DEPTH}"));
            }
            let item_id = r.u8()?;
            let item_ty = match TagType::from_id(item_id) {
                Some(t) => t,
                None => return r.err(format!("unknown list element type {item_id}")),
            };
            let count = array_len(r, 1, "list")?;
            if item_ty == End && count != 0 {
                return r.err("non-empty list of End tags");
            }
            let mut items = Vec::with_capacity(count.min(4096));
            for _ in 0..count {
                items.push(read_payload(r, item_ty, depth + 1)?);
            }
            Ok(Tag::List(items))
        }
        Compound => {
            if depth >= MAX_DEPTH {
                return r.err(format!("nesting deeper than {MAX_DEPTH}"));
            }
            let mut entries = Vec::new();
            loop {
                let id = r.u8()?;
                if id == TagType::End.id() {
                    break;
                }
                let sub = match TagType::from_id(id) {
                    Some(t) => t,
                    None => return r.err(format!("unknown tag type {id} in compound")),
                };
                let name = r.string()?;
                let value = read_payload(r, sub, depth + 1)?;
                entries.push((name, value));
            }
            Ok(Tag::Compound(entries))
        }
        IntArray => {
            let len = array_len(r, 4, "int array")?;
            let bytes = r.take(len * 4)?;
            let vals = bytes
                .chunks_exact(4)
                .map(|c| i32::from_be_bytes([c[0], c[1], c[2], c[3]]))
                .collect();
            Ok(Tag::IntArray(vals))
        }
    }
}

/// Read an `i32` count and validate it against the bytes that remain.
fn array_len(r: &mut Reader, bytes_per_item: usize, what: &str) -> Result<usize> {
    let raw = r.i32()?;
    if raw < 0 {
        return r.err(format!("negative {what} length {raw}"));
    }
    let len = raw as usize;
    let needed = len.saturating_mul(bytes_per_item);
    if needed > r.remaining() {
        return r.err(format!(
            "{what} length {len} needs {needed} bytes but only {} remain",
            r.remaining()
        ));
    }
    Ok(len)
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// Write `TAG_<type> <name> <payload>`.
fn write_named(out: &mut Vec<u8>, name: &str, tag: &Tag) -> Result<()> {
    let ty = tag.kind();
    if ty == TagType::End {
        return Err(Error::OutOfRange("cannot write a top-level End tag".into()));
    }
    out.push(ty.id());
    write_string(out, name)?;
    write_payload(out, tag)
}

fn write_payload(out: &mut Vec<u8>, tag: &Tag) -> Result<()> {
    match tag {
        Tag::End => {}
        Tag::Byte(v) => out.push(*v as u8),
        Tag::Short(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Float(v) => out.extend_from_slice(&v.to_bits().to_be_bytes()),
        Tag::Double(v) => out.extend_from_slice(&v.to_bits().to_be_bytes()),
        Tag::ByteArray(bytes) => {
            out.extend_from_slice(&(bytes.len() as i32).to_be_bytes());
            out.extend_from_slice(bytes);
        }
        Tag::String(s) => write_string(out, s)?,
        Tag::List(items) => {
            let item_ty = items.first().map(Tag::kind).unwrap_or(TagType::End);
            for item in items {
                if item.kind() != item_ty {
                    return Err(Error::OutOfRange(
                        "list contains mixed tag types".to_string(),
                    ));
                }
            }
            out.push(item_ty.id());
            out.extend_from_slice(&(items.len() as i32).to_be_bytes());
            for item in items {
                write_payload(out, item)?;
            }
        }
        Tag::Compound(entries) => {
            for (name, value) in entries {
                if value.kind() == TagType::End {
                    return Err(Error::OutOfRange(format!(
                        "compound key {name:?} has an End value"
                    )));
                }
                out.push(value.kind().id());
                write_string(out, name)?;
                write_payload(out, value)?;
            }
            out.push(TagType::End.id());
        }
        Tag::IntArray(values) => {
            out.extend_from_slice(&(values.len() as i32).to_be_bytes());
            for v in values {
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
    }
    Ok(())
}

fn write_string(out: &mut Vec<u8>, s: &str) -> Result<()> {
    let bytes = s.as_bytes();
    if bytes.len() > u16::MAX as usize {
        return Err(Error::OutOfRange(format!(
            "string longer than {} bytes",
            u16::MAX
        )));
    }
    out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_scalar_types_round_trip() {
        let tag = Tag::Compound(vec![
            ("b".into(), Tag::Byte(-7)),
            ("s".into(), Tag::Short(1234)),
            ("i".into(), Tag::Int(-2_000_000)),
            ("l".into(), Tag::Long(9_000_000_000)),
            ("f".into(), Tag::Float(0.5)),
            ("d".into(), Tag::Double(-3.25)),
            ("str".into(), Tag::String("hello".into())),
            ("ba".into(), Tag::ByteArray(vec![1, 2, 3, 250])),
            ("ia".into(), Tag::IntArray(vec![10, -20, 30])),
        ]);
        let bytes = to_bytes("root", &tag).unwrap();
        let (name, back) = from_bytes(&bytes).unwrap();
        assert_eq!(name, "root");
        assert_eq!(back, tag);
    }

    #[test]
    fn nested_lists_and_compounds_round_trip() {
        let tag = Tag::Compound(vec![
            (
                "list".into(),
                Tag::List(vec![Tag::Int(1), Tag::Int(2), Tag::Int(3)]),
            ),
            (
                "compounds".into(),
                Tag::List(vec![
                    Tag::Compound(vec![("x".into(), Tag::Int(1))]),
                    Tag::Compound(vec![("x".into(), Tag::Int(2))]),
                ]),
            ),
            ("empty".into(), Tag::List(vec![])),
        ]);
        let bytes = to_bytes("", &tag).unwrap();
        let (_, back) = from_bytes(&bytes).unwrap();
        assert_eq!(back, tag);
    }

    #[test]
    fn truncated_input_errors_not_panics() {
        let tag = Tag::Compound(vec![("i".into(), Tag::Int(7))]);
        let bytes = to_bytes("x", &tag).unwrap();
        for cut in 0..bytes.len() {
            // Any prefix must either parse to something or error; never panic.
            let _ = from_bytes(&bytes[..cut]);
        }
    }

    #[test]
    fn rejects_negative_array_length() {
        let mut bytes = vec![TagType::ByteArray.id()];
        bytes.extend_from_slice(&0u16.to_be_bytes()); // empty name
        bytes.extend_from_slice(&(-1i32).to_be_bytes());
        assert!(from_bytes(&bytes).is_err());
    }

    #[test]
    fn mixed_list_does_not_serialise() {
        let tag = Tag::List(vec![Tag::Byte(1), Tag::Int(2)]);
        assert!(to_bytes("r", &tag).is_err());
    }

    #[test]
    fn deep_nesting_is_rejected() {
        // Build deeply nested compounds without recursion in the test.
        let mut tag = Tag::Int(0);
        for _ in 0..(MAX_DEPTH + 10) {
            tag = Tag::Compound(vec![("k".into(), tag)]);
        }
        let mut out = Vec::new();
        if let Ok(()) = write_named(&mut out, "root", &tag) {
            assert!(from_bytes(&out).is_err());
        }
    }
}
