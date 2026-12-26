use std::fmt;
use std::sync::Arc;

use serde_json::Value;

/// Stream number within a stage (0 = primary, 1 = secondary, …).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct StreamId(pub u32);

impl StreamId {
    pub const PRIMARY: StreamId = StreamId(0);
    pub const SECONDARY: StreamId = StreamId(1);
    pub const TERTIARY: StreamId = StreamId(2);
}

impl fmt::Display for StreamId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// One pipeline record: zero or more bytes (IBM CMS Pipelines unit of transfer).
///
/// Optional cached JSON object: PARQUET, ARROW, and other JSON writers may attach the
/// `Value` they already built. `$field` lookups reuse it. Any constructor that
/// sets new bytes starts with no cache, so a stage that rewrites the record
/// cannot leave a stale object behind. Pass-through stages keep the `Arc`.
#[derive(Clone)]
pub struct Record {
    data: Vec<u8>,
    json: Option<Arc<Value>>,
}

impl PartialEq for Record {
    fn eq(&self, other: &Self) -> bool {
        self.data == other.data
    }
}

impl Eq for Record {}

impl Record {
    pub fn new(data: impl Into<Vec<u8>>) -> Self {
        Self {
            data: data.into(),
            json: None,
        }
    }

    pub fn empty() -> Self {
        Self {
            data: Vec::new(),
            json: None,
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn from_utf8_lossy_string(s: impl AsRef<str>) -> Self {
        Self::new(s.as_ref().as_bytes().to_vec())
    }

    pub fn to_string_lossy(&self) -> String {
        String::from_utf8_lossy(&self.data).into_owned()
    }

    /// Attach a JSON object that matches this record's bytes.
    ///
    /// Callers that rewrite bytes must build a new `Record` (no cache) or pass
    /// the object that matches the new bytes.
    pub fn with_json(mut self, value: Value) -> Self {
        self.set_cached_json(value);
        self
    }

    pub fn set_cached_json(&mut self, value: Value) {
        self.json = Some(Arc::new(value));
    }

    pub fn cached_json(&self) -> Option<&Value> {
        self.json.as_deref()
    }

    pub fn cached_json_arc(&self) -> Option<Arc<Value>> {
        self.json.clone()
    }

    pub fn has_cached_json(&self) -> bool {
        self.json.is_some()
    }
}

impl fmt::Debug for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match std::str::from_utf8(&self.data) {
            Ok(s) => write!(f, "Record({s:?})"),
            Err(_) => write!(f, "Record({} bytes)", self.data.len()),
        }
    }
}

impl From<Vec<u8>> for Record {
    fn from(data: Vec<u8>) -> Self {
        Self { data, json: None }
    }
}

impl From<&[u8]> for Record {
    fn from(data: &[u8]) -> Self {
        Self {
            data: data.to_vec(),
            json: None,
        }
    }
}

impl From<String> for Record {
    fn from(s: String) -> Self {
        Self {
            data: s.into_bytes(),
            json: None,
        }
    }
}

impl From<&str> for Record {
    fn from(s: &str) -> Self {
        Self {
            data: s.as_bytes().to_vec(),
            json: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn constructors_have_no_json_cache() {
        assert!(!Record::from("{\"a\":1}").has_cached_json());
        assert!(!Record::from(b"{\"a\":1}".as_slice()).has_cached_json());
        assert!(!Record::new(vec![1, 2, 3]).has_cached_json());
        assert!(!Record::empty().has_cached_json());
    }

    #[test]
    fn with_json_survives_clone_and_is_ignored_by_eq() {
        let v = json!({"a": 1});
        let a = Record::from("{\"a\":1}").with_json(v.clone());
        let b = a.clone();
        assert!(a.has_cached_json());
        assert!(b.has_cached_json());
        assert_eq!(a.cached_json(), Some(&v));
        let c = Record::from("{\"a\":1}");
        assert_eq!(a, c);
        assert_ne!(a, Record::from("{\"a\":2}"));
    }

    #[test]
    fn rewriting_bytes_drops_the_cache() {
        let rec = Record::from("{\"a\":1}").with_json(json!({"a": 1}));
        let rewritten = Record::from(rec.as_bytes().to_vec());
        assert!(!rewritten.has_cached_json());
        let via_string = Record::from(String::from_utf8_lossy(rec.as_bytes()).into_owned());
        assert!(!via_string.has_cached_json());
    }
}
