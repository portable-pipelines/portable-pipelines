//! Secrets that never print their value.

use std::fmt;
use std::sync::Arc;

/// An environment-variable secret. The value is read when the request is sent.
///
/// `Debug` and `Display` always write `***`.
#[derive(Clone)]
pub struct Secret {
    var: Arc<str>,
}

impl Secret {
    /// Name of the environment variable that holds the secret.
    pub fn from_env(var: impl Into<String>) -> Self {
        Self {
            var: Arc::from(var.into()),
        }
    }

    /// Environment variable name (not the value).
    pub fn var_name(&self) -> &str {
        &self.var
    }

    /// Read the value now. The name is safe to put in an error; the value is not.
    pub fn get(&self) -> Result<String, String> {
        std::env::var(&*self.var).map_err(|_| {
            format!(
                "environment variable {} is not set",
                self.var
            )
        })
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

/// Replaces known secret values with `***` in text and bytes.
#[derive(Clone, Debug, Default)]
pub struct Redactor {
    values: Vec<String>,
}

impl Redactor {
    pub fn new() -> Self {
        Self { values: Vec::new() }
    }

    /// Remember a secret value so later output can hide it.
    pub fn add(&mut self, value: impl Into<String>) {
        let value = value.into();
        if value.is_empty() {
            return;
        }
        if !self.values.iter().any(|v| v == &value) {
            self.values.push(value);
            self.values.sort_by_key(|s| usize::MAX - s.len());
        }
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn redact(&self, text: &str) -> String {
        let mut out = text.to_string();
        for v in &self.values {
            if out.contains(v) {
                out = out.replace(v, "***");
            }
        }
        out
    }

    pub fn redact_bytes(&self, data: &[u8]) -> Vec<u8> {
        let mut out = data.to_vec();
        for v in &self.values {
            let needle = v.as_bytes();
            if needle.is_empty() {
                continue;
            }
            let mut i = 0;
            while i + needle.len() <= out.len() {
                if &out[i..i + needle.len()] == needle {
                    out.splice(i..i + needle.len(), b"***".iter().copied());
                    i += 3;
                } else {
                    i += 1;
                }
            }
        }
        out
    }

    /// True when `value` is one of the remembered secrets.
    pub fn hides(&self, value: &str) -> bool {
        self.values.iter().any(|v| v == value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_never_prints_value() {
        std::env::set_var("PIPE_NET_SECRET_TEST", "super-secret-value");
        let s = Secret::from_env("PIPE_NET_SECRET_TEST");
        assert_eq!(s.get().unwrap(), "super-secret-value");
        assert_eq!(format!("{s}"), "***");
        assert_eq!(format!("{s:?}"), "***");
        std::env::remove_var("PIPE_NET_SECRET_TEST");
    }

    #[test]
    fn redactor_replaces_longer_first() {
        let mut r = Redactor::new();
        r.add("ab");
        r.add("abcd");
        assert_eq!(r.redact("xxabcdyy"), "xx***yy");
        assert_eq!(
            String::from_utf8(r.redact_bytes(b"xxabcdyy")).unwrap(),
            "xx***yy"
        );
    }
}
