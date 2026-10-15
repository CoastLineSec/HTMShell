//! Exact, shared semantic bytes. Large immutable literal payloads and nested
//! versions are retained once rather than copied into every instance version.

use super::ComponentInputValue;
use crate::{MAX_CANDIDATE_BYTES, PackageErrorKind, PackageLoadError};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, OnceLock};

#[derive(Debug)]
enum Part {
    Text(Arc<str>),
    Value(Arc<ComponentInputValue>),
    Version(SharedSemanticVersion),
}

#[derive(Debug)]
struct Data {
    parts: Vec<Part>,
    byte_len: usize,
    flat: OnceLock<String>,
}

#[derive(Debug, Clone)]
pub(super) struct SharedSemanticVersion(Arc<Data>);

impl SharedSemanticVersion {
    pub(super) fn byte_len(&self) -> usize {
        self.0.byte_len
    }

    pub(super) fn as_str(&self) -> &str {
        self.0.flat.get_or_init(|| {
            let mut bytes = Vec::with_capacity(self.byte_len());
            bytes.extend(Bytes::new(self));
            String::from_utf8(bytes).expect("semantic segments are valid UTF-8")
        })
    }

    #[cfg(test)]
    pub(super) fn is_materialized(&self) -> bool {
        self.0.flat.get().is_some()
    }
}

impl PartialEq for SharedSemanticVersion {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.byte_len() == other.byte_len() && Bytes::new(self).eq(Bytes::new(other)))
    }
}

impl Eq for SharedSemanticVersion {}

impl PartialOrd for SharedSemanticVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SharedSemanticVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        if Arc::ptr_eq(&self.0, &other.0) {
            Ordering::Equal
        } else {
            Bytes::new(self).cmp(Bytes::new(other))
        }
    }
}

impl Hash for SharedSemanticVersion {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // Hashing is only a collection optimization, never semantic identity.
        // Equality always compares the exact framed bytes on a hash collision.
        self.byte_len().hash(state);
        for byte in Bytes::new(self) {
            state.write_u8(byte);
        }
    }
}

enum Frame<'a> {
    Parts(std::slice::Iter<'a, Part>),
    Bytes(Cow<'a, str>, usize),
}

struct Bytes<'a> {
    stack: Vec<Frame<'a>>,
}

impl<'a> Bytes<'a> {
    fn new(value: &'a SharedSemanticVersion) -> Self {
        Self {
            stack: vec![Frame::Parts(value.0.parts.iter())],
        }
    }
}

impl Iterator for Bytes<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            match self.stack.last_mut()? {
                Frame::Bytes(value, index) => {
                    if let Some(byte) = value.as_bytes().get(*index).copied() {
                        *index += 1;
                        return Some(byte);
                    }
                    self.stack.pop();
                }
                Frame::Parts(parts) => match parts.next() {
                    Some(Part::Text(value)) => {
                        self.stack.push(Frame::Bytes(Cow::Borrowed(value), 0))
                    }
                    Some(Part::Value(value)) => {
                        self.stack.push(Frame::Bytes(value.canonical_value(), 0))
                    }
                    Some(Part::Version(value)) => {
                        self.stack.push(Frame::Parts(value.0.parts.iter()))
                    }
                    None => {
                        self.stack.pop();
                    }
                },
            }
        }
    }
}

pub(super) struct SemanticVersionBuilder {
    parts: Vec<Part>,
    pending: String,
    byte_len: Option<usize>,
}

impl SemanticVersionBuilder {
    pub(super) fn new(domain: &str) -> Self {
        Self {
            parts: Vec::new(),
            pending: domain.to_owned(),
            byte_len: Some(domain.len()),
        }
    }

    fn add_len(&mut self, amount: usize) {
        self.byte_len = self.byte_len.and_then(|length| length.checked_add(amount));
    }

    fn prefix(&mut self, byte_len: usize) {
        let prefix = format!("{byte_len}:");
        self.add_len(prefix.len());
        self.pending.push_str(&prefix);
        self.add_len(byte_len);
    }

    fn flush(&mut self) {
        if !self.pending.is_empty() {
            self.parts
                .push(Part::Text(std::mem::take(&mut self.pending).into()));
        }
    }

    pub(super) fn field(&mut self, value: &str) {
        self.prefix(value.len());
        self.pending.push_str(value);
    }

    pub(super) fn value(&mut self, value: &Arc<ComponentInputValue>) {
        self.prefix(value.canonical_value().len());
        self.flush();
        self.parts.push(Part::Value(Arc::clone(value)));
    }

    pub(super) fn version(&mut self, value: &SharedSemanticVersion) {
        self.prefix(value.byte_len());
        self.flush();
        self.parts.push(Part::Version(value.clone()));
    }

    pub(super) fn shared_string(&mut self, value: &Arc<str>) {
        self.prefix(value.len());
        self.flush();
        self.parts.push(Part::Text(Arc::clone(value)));
    }

    pub(super) fn finish(mut self) -> Result<SharedSemanticVersion, PackageLoadError> {
        let byte_len = self.byte_len.ok_or_else(|| {
            PackageLoadError::new(
                PackageErrorKind::ComponentInputSemanticVersionLimit,
                "component semantic version length exceeds the target address space",
            )
        })?;
        if !u64::try_from(byte_len).is_ok_and(|length| length <= MAX_CANDIDATE_BYTES) {
            return Err(PackageLoadError::new(
                PackageErrorKind::ComponentInputSemanticVersionLimit,
                format!("component semantic version exceeds {MAX_CANDIDATE_BYTES} encoded bytes"),
            ));
        }
        self.flush();
        Ok(SharedSemanticVersion(Arc::new(Data {
            parts: self.parts,
            byte_len,
            flat: OnceLock::new(),
        })))
    }
}

#[cfg(test)]
#[path = "shared_version_tests.rs"]
mod tests;
