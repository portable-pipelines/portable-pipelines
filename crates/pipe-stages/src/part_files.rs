//! Hive-style partition folders and Spark housekeeping names.
//!
//! Shared by PARQUET and ARROW folder readers.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::json_row::csv_detect_number;

pub(crate) struct PartFile {
    pub path: PathBuf,
    pub partitions: Vec<(String, Value)>,
}

pub(crate) fn skip_entry_name(name: &str) -> bool {
    name.starts_with('_') || name.starts_with('.') || name.ends_with(".crc")
}

pub(crate) fn collect_part_files(
    root: &Path,
    is_part: fn(&str) -> bool,
) -> Result<Vec<PartFile>, String> {
    let mut out = Vec::new();
    walk_parts(root, &mut Vec::new(), &mut out, is_part)?;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

fn walk_parts(
    dir: &Path,
    stack: &mut Vec<(String, Value)>,
    out: &mut Vec<PartFile>,
    is_part: fn(&str) -> bool,
) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("file read {}: {e}", dir.display()))?;
    for ent in entries {
        let ent = ent.map_err(|e| format!("file read {}: {e}", dir.display()))?;
        let name = ent.file_name();
        let name = name.to_string_lossy();
        if skip_entry_name(&name) {
            continue;
        }
        let path = ent.path();
        let ft = ent
            .file_type()
            .map_err(|e| format!("file read {}: {e}", path.display()))?;
        if ft.is_dir() {
            let pushed = hive_partition(&name);
            if let Some(p) = pushed.clone() {
                stack.push(p);
            }
            walk_parts(&path, stack, out, is_part)?;
            if pushed.is_some() {
                stack.pop();
            }
        } else if ft.is_file() && is_part(&name) {
            out.push(PartFile {
                path,
                partitions: stack.clone(),
            });
        }
    }
    Ok(())
}

pub(crate) fn hive_partition(name: &str) -> Option<(String, Value)> {
    let eq = name.find('=')?;
    if eq == 0 {
        return None;
    }
    let key = percent_decode(&name[..eq]);
    if key.is_empty() {
        return None;
    }
    let raw = percent_decode(&name[eq + 1..]);
    if raw == "__HIVE_DEFAULT_PARTITION__" {
        return Some((key, Value::Null));
    }
    Some((key, partition_json(&raw)))
}

fn partition_json(s: &str) -> Value {
    match csv_detect_number(s) {
        Some(n) if n.as_i64().is_some() || n.as_u64().is_some() => Value::Number(n),
        _ => Value::String(s.to_string()),
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (from_hex(bytes[i + 1]), from_hex(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_spark_housekeeping_names() {
        assert!(skip_entry_name("_SUCCESS"));
        assert!(skip_entry_name("._SUCCESS.crc"));
        assert!(skip_entry_name("_temporary"));
        assert!(skip_entry_name("_delta_log"));
        assert!(skip_entry_name(".hidden"));
        assert!(skip_entry_name("part-00000.parquet.crc"));
        assert!(!skip_entry_name("part-00000.snappy.parquet"));
        assert!(!skip_entry_name("rows.arrow"));
    }

    #[test]
    fn hive_partition_integer_string_and_null() {
        assert_eq!(
            hive_partition("region=East"),
            Some(("region".into(), Value::String("East".into())))
        );
        assert_eq!(
            hive_partition("year=2024"),
            Some(("year".into(), Value::from(2024)))
        );
        assert_eq!(
            hive_partition("qty=__HIVE_DEFAULT_PARTITION__"),
            Some(("qty".into(), Value::Null))
        );
        assert_eq!(
            hive_partition("label=007"),
            Some(("label".into(), Value::String("007".into())))
        );
        assert_eq!(
            hive_partition("city=New%20York"),
            Some(("city".into(), Value::String("New York".into())))
        );
        assert!(hive_partition("plain").is_none());
    }
}
