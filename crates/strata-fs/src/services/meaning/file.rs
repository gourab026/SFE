// SPDX-License-Identifier: MIT

//! The index file: a versioned binary list of names and documents with their
//! 8-bit vectors. JSON would be several times larger and slower to load.
//!
//! Layout, little-endian: magic, format version (u32), model id (u32 length,
//! bytes); then names (u32 count; each: u32 length, bytes, vector); then
//! documents (u32 count; each: u32 length, path bytes, size u64, modified u64,
//! u8 vector count, vectors). A vector is a scale (f32), a u16 length and the
//! values.

use std::{collections::HashMap, path::PathBuf};

use super::{Document, PrivateIndex, Vector};

const MAGIC: &[u8; 8] = b"SFEMEANS";
const FORMAT_VERSION: u32 = 1;

pub(super) fn encode(
    model: &str,
    names: &HashMap<String, Vector>,
    documents: &HashMap<PathBuf, Document>,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    put_bytes(&mut out, model.as_bytes());
    put_len(&mut out, names.len());
    for (name, vector) in names {
        put_bytes(&mut out, name.as_bytes());
        put_vector(&mut out, vector);
    }
    let documents: Vec<_> = documents
        .iter()
        .filter_map(|(path, document)| Some((path.to_str()?, document)))
        .collect();
    put_len(&mut out, documents.len());
    for (path, document) in documents {
        put_bytes(&mut out, path.as_bytes());
        out.extend_from_slice(&document.size.to_le_bytes());
        out.extend_from_slice(&document.modified.to_le_bytes());
        out.push(u8::try_from(document.vectors.len()).unwrap_or(u8::MAX));
        for vector in document.vectors.iter().take(usize::from(u8::MAX)) {
            put_vector(&mut out, vector);
        }
    }
    out
}

type Loaded = (HashMap<String, Vector>, HashMap<PathBuf, Document>);

/// A missing, damaged or older file, or one made by another model, reads as
/// empty, so reading starts over.
pub(super) fn load(index: &PrivateIndex, model: &str, max_bytes: u64) -> Loaded {
    index
        .read(max_bytes)
        .and_then(|bytes| decode(&bytes, model))
        .unwrap_or_default()
}

pub(super) fn decode(bytes: &[u8], model: &str) -> Option<Loaded> {
    let mut input = Input(bytes);
    if input.take(MAGIC.len())? != MAGIC
        || input.u32()? != FORMAT_VERSION
        || input.bytes()? != model.as_bytes()
    {
        return None;
    }
    let mut names = HashMap::new();
    for _ in 0..input.u32()? {
        let name = String::from_utf8(input.bytes()?.to_vec()).ok()?;
        names.insert(name, input.vector()?);
    }
    let mut documents = HashMap::new();
    for _ in 0..input.u32()? {
        let path = PathBuf::from(std::str::from_utf8(input.bytes()?).ok()?);
        let size = input.u64()?;
        let modified = input.u64()?;
        let count = input.take(1)?[0];
        let vectors = (0..count)
            .map(|_| input.vector())
            .collect::<Option<Vec<_>>>()?;
        documents.insert(
            path,
            Document {
                size,
                modified,
                vectors,
            },
        );
    }
    input.0.is_empty().then_some((names, documents))
}

fn put_len(out: &mut Vec<u8>, len: usize) {
    out.extend_from_slice(&u32::try_from(len).unwrap_or(u32::MAX).to_le_bytes());
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put_len(out, bytes.len());
    out.extend_from_slice(bytes);
}

fn put_vector(out: &mut Vec<u8>, vector: &Vector) {
    out.extend_from_slice(&vector.scale.to_le_bytes());
    let len = u16::try_from(vector.values.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend(
        vector
            .values
            .iter()
            .take(usize::from(len))
            .map(|value| value.to_le_bytes()[0]),
    );
}

/// Reads from untrusted bytes; every step checks what is left.
struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        if count > self.0.len() {
            return None;
        }
        let (taken, rest) = self.0.split_at(count);
        self.0 = rest;
        Some(taken)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let len = usize::try_from(self.u32()?).ok()?;
        self.take(len)
    }

    fn vector(&mut self) -> Option<Vector> {
        let scale = f32::from_le_bytes(self.take(4)?.try_into().ok()?);
        let len = u16::from_le_bytes(self.take(2)?.try_into().ok()?);
        let values = self
            .take(usize::from(len))?
            .iter()
            .map(|byte| i8::from_le_bytes([*byte]))
            .collect();
        scale.is_finite().then_some(Vector { values, scale })
    }
}
