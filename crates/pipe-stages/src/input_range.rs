//! `inputRange` from Author's Edition 1.1.11 pp.195–196 (syntactic variables).
//!
//! JOINCONT `RANGE`, UNIQUE, PICK, ZONE, LOOKUP, SPEC, XLATE, INSERT, THREEWAY,
//! COLLATE, MERGE, DEAL, and GATHER consume it. Column, word, and
//! field ranges are supported, with `SUBSTRING … OF`, `WORDSEPARATOR`/`WS`, and
//! `FIELDSEPARATOR`/`FS`. Blanks are optional after `WORDS`/`FIELDS` (p.196),
//! so `w1` and `word 1` are the same. Portable ASCII: blank/word separator is
//! X'20' (book cites EBCDIC X'40'); default field/tab separator is HT X'09'
//! (book cites EBCDIC X'05').

use pipe_core::Record;

use crate::common::matches_abbrev;
use crate::json_row::{
    extract_json_field_bytes, lookup_json_field, lookup_json_field_bytes, parse_json_field_ref,
    FieldSeg,
};
pub use crate::xrange::parse_xorc;

/// Default blank (portable ASCII space; book xorc BLANK is EBCDIC X'40').
pub const WORD_SEP: u8 = b' ';
/// Default field separator (portable ASCII HT; book default is EBCDIC X'05').
pub const FIELD_SEP: u8 = b'\t';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pos {
    /// 1-based from the start when positive; from the end when negative (`-1` is last).
    Signed(i32),
    Star,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColRange {
    One(Pos),
    Span { start: Pos, end: Pos },
    Length { start: Pos, len: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Units {
    Columns,
    Words {
        sep: u8,
    },
    Fields {
        sep: u8,
    },
    /// Portable `$name` / `$a.b` / `$items.0` field path (not IBM). Dummy
    /// `range` unused.
    JsonField {
        path: Vec<FieldSeg>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangePart {
    pub units: Units,
    pub range: ColRange,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputRange {
    /// Applied inside-out: last is the outermost `SUBSTRING`.
    pub parts: Vec<RangePart>,
}

/// Parse one `inputRange` from `args` starting at `i`. Advances `i`.
pub fn parse_input_range(args: &[String], i: &mut usize) -> Result<InputRange, String> {
    parse_input_range_with(args, i, WORD_SEP, FIELD_SEP).map(|(r, _, _)| r)
}

/// Like [`parse_input_range`], carrying persistent word/field separators (SPEC
/// Note 5: `WORDSEPARATOR` / `FIELDSEPARATOR` remain in effect until re-specified).
pub fn parse_input_range_with(
    args: &[String],
    i: &mut usize,
    mut word_sep: u8,
    mut field_sep: u8,
) -> Result<(InputRange, u8, u8), String> {
    // Leading WORDSEPARATOR / FIELDSEPARATOR (remain in effect).
    while *i < args.len() {
        let upper = args[*i].to_ascii_uppercase();
        if is_wordsep(&upper) {
            *i += 1;
            word_sep = take_xorc(args, i, "WORDSEPARATOR")?;
        } else if is_fieldsep(&upper) {
            *i += 1;
            field_sep = take_xorc(args, i, "FIELDSEPARATOR")?;
        } else {
            break;
        }
    }

    let mut substrings = Vec::new();
    while *i < args.len() {
        let upper = args[*i].to_ascii_uppercase();
        if matches_abbrev(&upper, "SUBSTRING", 6) {
            *i += 1;
            let part = parse_range_part(args, i, word_sep, field_sep)?;
            if *i >= args.len() || !args[*i].eq_ignore_ascii_case("OF") {
                return Err("SUBSTRING requires OF".into());
            }
            *i += 1;
            substrings.push(part);
        } else {
            break;
        }
    }

    let inner = parse_range_part(args, i, word_sep, field_sep)?;
    let mut parts = vec![inner];
    parts.extend(substrings);
    Ok((InputRange { parts }, word_sep, field_sep))
}

fn parse_range_part(
    args: &[String],
    i: &mut usize,
    mut word_sep: u8,
    mut field_sep: u8,
) -> Result<RangePart, String> {
    if *i >= args.len() {
        return Err("incomplete inputRange".into());
    }

    // Optional separator override immediately before WORDS/FIELDS.
    let upper = args[*i].to_ascii_uppercase();
    if is_wordsep(&upper) {
        *i += 1;
        word_sep = take_xorc(args, i, "WORDSEPARATOR")?;
    } else if is_fieldsep(&upper) {
        *i += 1;
        field_sep = take_xorc(args, i, "FIELDSEPARATOR")?;
    }

    if *i >= args.len() {
        return Err("incomplete inputRange".into());
    }
    if let Some(path) = parse_json_field_ref(&args[*i]) {
        *i += 1;
        return Ok(RangePart {
            units: Units::JsonField { path },
            range: ColRange::One(Pos::Signed(1)),
        });
    }
    // `w1` / `word1` / `f2` — blanks optional after WORDS/FIELDS (p.196, p.157).
    if let Some((fields, rest)) = split_words_fields_token(&args[*i]) {
        let range = if rest.is_empty() {
            *i += 1;
            take_col_range(args, i, if fields { "FIELDS" } else { "WORDS" })?
        } else {
            let range = parse_col_range_token(rest).ok_or_else(|| {
                format!(
                    "{} requires a range, got {rest}",
                    if fields { "FIELDS" } else { "WORDS" }
                )
            })?;
            *i += 1;
            finalize_col_range(range)?
        };
        return Ok(RangePart {
            units: if fields {
                Units::Fields { sep: field_sep }
            } else {
                Units::Words { sep: word_sep }
            },
            range,
        });
    }
    let upper = args[*i].to_ascii_uppercase();
    if is_words(&upper) {
        *i += 1;
        let range = take_col_range(args, i, "WORDS")?;
        return Ok(RangePart {
            units: Units::Words { sep: word_sep },
            range,
        });
    }
    if is_fields(&upper) {
        *i += 1;
        let range = take_col_range(args, i, "FIELDS")?;
        return Ok(RangePart {
            units: Units::Fields { sep: field_sep },
            range,
        });
    }

    let range = take_col_range(args, i, "column range")?;
    Ok(RangePart {
        units: Units::Columns,
        range,
    })
}

fn take_col_range(args: &[String], i: &mut usize, what: &str) -> Result<ColRange, String> {
    if *i >= args.len() {
        return Err(format!("{what} requires a range"));
    }
    let tok = &args[*i];
    let range =
        parse_col_range_token(tok).ok_or_else(|| format!("{what} requires a range, got {tok}"))?;
    let range = finalize_col_range(range)?;
    *i += 1;
    Ok(range)
}

fn take_xorc(args: &[String], i: &mut usize, what: &str) -> Result<u8, String> {
    if *i >= args.len() {
        return Err(format!("{what} requires an xorc"));
    }
    let b = parse_xorc(&args[*i])?;
    *i += 1;
    Ok(b)
}

/// Shape of a column/word/field range token (`1`, `1-3`, `1.2`, `1;-1`, `*-*`).
pub fn parse_col_range_token(s: &str) -> Option<ColRange> {
    if let Some((left, right)) = split_once_unescaped(s, ';') {
        let start = parse_snumber(left)?;
        let end = parse_snumber(right)?;
        return Some(ColRange::Span {
            start: Pos::Signed(start),
            end: Pos::Signed(end),
        });
    }
    if let Some((left, right)) = split_once_unescaped(s, '.') {
        if !left.is_empty() && !right.is_empty() {
            let start = parse_numorstar(left)?;
            let len = right.parse::<usize>().ok()?;
            return Some(ColRange::Length { start, len });
        }
    }
    // Hyphen range: not a leading sign. `-2;-1` uses semicolon; `1-3` / `*-*` here.
    if let Some(idx) = s
        .char_indices()
        .find_map(|(i, c)| if c == '-' && i > 0 { Some(i) } else { None })
    {
        let left = &s[..idx];
        let right = &s[idx + 1..];
        if !left.is_empty() && !right.is_empty() {
            if let (Some(start), Some(end)) = (parse_numorstar(left), parse_numorstar(right)) {
                return Some(ColRange::Span { start, end });
            }
        }
    }
    if s == "*" {
        // Lone `*` is not a listed range form (use `1-*` or `*-*`).
        return None;
    }
    let n = parse_snumber(s)?;
    Some(ColRange::One(Pos::Signed(n)))
}

fn parse_numorstar(s: &str) -> Option<Pos> {
    if s == "*" {
        return Some(Pos::Star);
    }
    parse_snumber(s).map(Pos::Signed)
}

fn parse_snumber(s: &str) -> Option<i32> {
    if s.is_empty() {
        return None;
    }
    s.parse::<i32>().ok()
}

fn split_once_unescaped(s: &str, sep: char) -> Option<(&str, &str)> {
    let i = s.find(sep)?;
    Some((&s[..i], &s[i + sep.len_utf8()..]))
}

fn finalize_col_range(range: ColRange) -> Result<ColRange, String> {
    match range {
        ColRange::Span { start, end } => {
            if let (Pos::Signed(a), Pos::Signed(b)) = (start, end) {
                // Same-sign pair: first must be ≤ second (pp.156, 195–196, 498).
                // Opposite signs are allowed and may yield a null field at extract time.
                if ((a > 0 && b > 0) || (a < 0 && b < 0)) && a > b {
                    return Err(format!("ending column is before the beginning ({a}…{b})"));
                }
            }
            Ok(range)
        }
        ColRange::Length { len, .. } => {
            if len == 0 {
                return Err("range length must be positive".into());
            }
            Ok(range)
        }
        other => Ok(other),
    }
}

/// `WORDSEPARATOR` (min 7 / `WORDSEP`) or synonym `WS` (p.196).
pub fn is_word_separator_kw(s: &str) -> bool {
    is_wordsep(&s.to_ascii_uppercase())
}

/// `FIELDSEPARATOR` (min 7 / `FIELDSEP`) or synonym `FS` (p.196).
pub fn is_field_separator_kw(s: &str) -> bool {
    is_fieldsep(&s.to_ascii_uppercase())
}

fn is_wordsep(upper: &str) -> bool {
    matches_abbrev(upper, "WORDSEPARATOR", 7) || upper == "WS"
}

fn is_fieldsep(upper: &str) -> bool {
    matches_abbrev(upper, "FIELDSEPARATOR", 7) || upper == "FS"
}

/// Split `w1` / `word2-4` / `f3` into (is_fields, range-rest). Bare `WORD`/`F`
/// yields an empty rest (the range is the next token).
fn split_words_fields_token(s: &str) -> Option<(bool, &str)> {
    let upper = s.to_ascii_uppercase();
    if is_wordsep(&upper) || is_fieldsep(&upper) {
        return None;
    }
    for (kw, fields) in [
        ("WORDS", false),
        ("WORD", false),
        ("FIELDS", true),
        ("FIELD", true),
    ] {
        if upper.starts_with(kw) {
            let rest = &s[kw.len()..];
            if rest.is_empty() {
                return Some((fields, rest));
            }
            if parse_col_range_token(rest).is_some() {
                return Some((fields, rest));
            }
            return None;
        }
    }
    if s.len() > 1 {
        if upper.as_bytes()[0] == b'W' {
            let rest = &s[1..];
            if parse_col_range_token(rest).is_some() {
                return Some((false, rest));
            }
        } else if upper.as_bytes()[0] == b'F' {
            let rest = &s[1..];
            if parse_col_range_token(rest).is_some() {
                return Some((true, rest));
            }
        }
    }
    None
}

fn is_words(upper: &str) -> bool {
    matches_abbrev(upper, "WORDS", 1) && upper.as_bytes()[0] == b'W'
}

fn is_fields(upper: &str) -> bool {
    matches_abbrev(upper, "FIELDS", 1) && upper.as_bytes()[0] == b'F'
}

/// True when `s` can begin an `inputRange` (column token or WORDS/FIELDS/…).
pub fn looks_like_input_range_start(s: &str) -> bool {
    let upper = s.to_ascii_uppercase();
    is_wordsep(&upper)
        || is_fieldsep(&upper)
        || is_words(&upper)
        || is_fields(&upper)
        || split_words_fields_token(s).is_some()
        || matches_abbrev(&upper, "SUBSTRING", 6)
        || parse_json_field_ref(s).is_some()
        || parse_col_range_token(s).is_some()
}

/// Bytes selected by `range` from `record`.
pub fn extract_input_range(record: &[u8], range: &InputRange) -> Vec<u8> {
    extract_input_range_checked(record, range).unwrap_or_default()
}

/// Like [`extract_input_range`], but a `$name` range on a non-object record is
/// an error (SPEC and PICK use this).
pub fn extract_input_range_checked(record: &[u8], range: &InputRange) -> Result<Vec<u8>, String> {
    let mut cur = record.to_vec();
    for part in &range.parts {
        cur = extract_part_checked(&cur, part)?;
    }
    Ok(cur)
}

/// Like [`extract_input_range_checked`], using a cached JSON object when present.
pub fn extract_input_range_on(record: &mut Record, range: &InputRange) -> Result<Vec<u8>, String> {
    if range.parts.is_empty() {
        return Ok(record.as_bytes().to_vec());
    }
    let mut cur: Option<Vec<u8>> = None;
    for (i, part) in range.parts.iter().enumerate() {
        if i == 0 {
            if let Units::JsonField { path } = &part.units {
                cur = Some(match lookup_json_field(record, path)? {
                    Some(v) => crate::json_row::display_json_value(&v),
                    None => Vec::new(),
                });
                continue;
            }
            cur = Some(extract_part_checked(record.as_bytes(), part)?);
        } else {
            let bytes = cur.as_deref().unwrap_or(&[]);
            cur = Some(extract_part_checked(bytes, part)?);
        }
    }
    Ok(cur.unwrap_or_default())
}

impl InputRange {
    /// Sole `$name` / `$a.b` / `$items.0` part, when the range is only that field.
    pub fn sole_json_field(&self) -> Option<&[FieldSeg]> {
        if self.parts.len() != 1 {
            return None;
        }
        match &self.parts[0].units {
            Units::JsonField { path } => Some(path.as_slice()),
            _ => None,
        }
    }

    pub fn has_json_field(&self) -> bool {
        self.parts
            .iter()
            .any(|p| matches!(&p.units, Units::JsonField { .. }))
    }
}

/// Half-open byte span of `range` in `record`.
///
/// `present` is false when GETRANGE would report the range missing (tutorial
/// p.101): the starting column, word, or field is not in the record. A present
/// null field (empty FIELD, opposite-end null) has `start == end` at the
/// beginning of that field. Nested `SUBSTRING … OF` is applied inside-out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocatedSpan {
    pub start: usize,
    pub end: usize,
    pub present: bool,
}

/// Locate `range` as a contiguous span of `record`.
pub fn locate_input_range(record: &[u8], range: &InputRange) -> LocatedSpan {
    let mut view = record.to_vec();
    let mut abs_start = 0usize;
    let mut span = LocatedSpan {
        start: 0,
        end: record.len(),
        present: true,
    };
    for part in &range.parts {
        let loc = locate_part(&view, part);
        if !loc.present {
            return LocatedSpan {
                start: 0,
                end: 0,
                present: false,
            };
        }
        span = LocatedSpan {
            start: abs_start + loc.start,
            end: abs_start + loc.end,
            present: true,
        };
        view = view.get(loc.start..loc.end).unwrap_or(&[]).to_vec();
        abs_start = span.start;
    }
    span
}

/// True when the innermost range start is counted from the end (`-1` is last).
pub fn range_start_from_end(range: &InputRange) -> bool {
    let Some(part) = range.parts.first() else {
        return false;
    };
    matches!(
        part.range,
        ColRange::One(Pos::Signed(n))
            | ColRange::Span {
                start: Pos::Signed(n),
                ..
            }
            | ColRange::Length {
                start: Pos::Signed(n),
                ..
            } if n < 0
    )
}

fn locate_part(record: &[u8], part: &RangePart) -> LocatedSpan {
    match &part.units {
        Units::Columns => locate_columns(record.len(), part.range),
        Units::Words { sep } => locate_units(record, *sep, false, part.range),
        Units::Fields { sep } => locate_units(record, *sep, true, part.range),
        Units::JsonField { path } => match lookup_json_field_bytes(record, path) {
            Ok(Some(_)) => LocatedSpan {
                start: 0,
                end: 0,
                present: true,
            },
            Ok(None) | Err(_) => LocatedSpan {
                start: 0,
                end: 0,
                present: false,
            },
        },
    }
}

fn start_exists(range: ColRange, n: usize) -> bool {
    let pos = match range {
        ColRange::One(p) => p,
        ColRange::Span { start, .. } => start,
        ColRange::Length { start, .. } => start,
    };
    matches!(resolve_index(pos, n, true), Some(c) if (1..=n).contains(&c))
}

fn locate_columns(n: usize, range: ColRange) -> LocatedSpan {
    if n == 0 || !start_exists(range, n) {
        return LocatedSpan {
            start: 0,
            end: 0,
            present: false,
        };
    }
    match range {
        ColRange::One(pos) => {
            let c = resolve_index(pos, n, true).expect("start exists");
            LocatedSpan {
                start: c - 1,
                end: c,
                present: true,
            }
        }
        ColRange::Span { start, end } => {
            let s = resolve_index(start, n, true).expect("start exists");
            let e = resolve_index(end, n, false).unwrap_or(0);
            let start_i = s - 1;
            if e == 0 || e < s {
                LocatedSpan {
                    start: start_i,
                    end: start_i,
                    present: true,
                }
            } else {
                LocatedSpan {
                    start: start_i,
                    end: e.min(n),
                    present: true,
                }
            }
        }
        ColRange::Length { start, len } => {
            let s = resolve_index(start, n, true).expect("start exists");
            let start_i = s - 1;
            LocatedSpan {
                start: start_i,
                end: (start_i.saturating_add(len)).min(n),
                present: true,
            }
        }
    }
}

fn locate_units(record: &[u8], sep: u8, keep_empty: bool, range: ColRange) -> LocatedSpan {
    let spans = unit_spans(record, sep, keep_empty);
    let n = spans.len();
    if n == 0 || !start_exists(range, n) {
        return LocatedSpan {
            start: 0,
            end: 0,
            present: false,
        };
    }
    match range {
        ColRange::One(pos) => {
            let c = resolve_index(pos, n, true).expect("start exists");
            let (s, e) = spans[c - 1];
            LocatedSpan {
                start: s,
                end: e,
                present: true,
            }
        }
        ColRange::Span { start, end } => {
            let s = resolve_index(start, n, true).expect("start exists");
            let e = resolve_index(end, n, false).unwrap_or(0);
            let start_byte = spans[s - 1].0;
            if e == 0 || e < s {
                LocatedSpan {
                    start: start_byte,
                    end: start_byte,
                    present: true,
                }
            } else {
                let last = (e - 1).min(n - 1);
                LocatedSpan {
                    start: start_byte,
                    end: spans[last].1,
                    present: true,
                }
            }
        }
        ColRange::Length { start, len } => {
            let s = resolve_index(start, n, true).expect("start exists");
            let start_byte = spans[s - 1].0;
            let last = (s - 1).saturating_add(len.saturating_sub(1)).min(n - 1);
            LocatedSpan {
                start: start_byte,
                end: spans[last].1,
                present: true,
            }
        }
    }
}

/// 0-based indexes in `record` selected by `range` (same bytes as
/// [`extract_input_range`], with source positions).
///
/// XLATE (1.1.11 p.607 Note 5) computes range locations from the original
/// record, then translates those columns. Nested `SUBSTRING … OF` is applied
/// inside-out, matching extract.
pub fn input_range_positions(record: &[u8], range: &InputRange) -> Vec<usize> {
    let mut bytes = record.to_vec();
    let mut idx: Vec<usize> = (0..record.len()).collect();
    for part in &range.parts {
        (bytes, idx) = select_part_positions(&bytes, &idx, part);
    }
    idx
}

fn select_part_positions(bytes: &[u8], idx: &[usize], part: &RangePart) -> (Vec<u8>, Vec<usize>) {
    debug_assert_eq!(bytes.len(), idx.len());
    match &part.units {
        Units::Columns => slice_positions(bytes, idx, part.range),
        Units::Words { sep } => unit_positions(bytes, idx, *sep, false, part.range),
        Units::Fields { sep } => unit_positions(bytes, idx, *sep, true, part.range),
        Units::JsonField { path } => {
            let got = extract_json_field_bytes(bytes, path);
            let dummy = vec![0; got.len()];
            (got, dummy)
        }
    }
}

fn slice_positions(bytes: &[u8], idx: &[usize], range: ColRange) -> (Vec<u8>, Vec<usize>) {
    let Some((a, b)) = resolve_range(range, bytes.len()) else {
        return (Vec::new(), Vec::new());
    };
    let b = b.min(bytes.len());
    let a = a.min(b);
    (bytes[a..b].to_vec(), idx[a..b].to_vec())
}

fn unit_positions(
    bytes: &[u8],
    idx: &[usize],
    sep: u8,
    keep_empty: bool,
    range: ColRange,
) -> (Vec<u8>, Vec<usize>) {
    let spans = unit_spans(bytes, sep, keep_empty);
    if spans.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let Some((a, b)) = resolve_range(range, spans.len()) else {
        return (Vec::new(), Vec::new());
    };
    if a >= b || a >= spans.len() {
        return (Vec::new(), Vec::new());
    }
    let last = (b - 1).min(spans.len() - 1);
    let start = spans[a].0;
    let end = spans[last].1.min(bytes.len());
    if start >= end || start > bytes.len() {
        (Vec::new(), Vec::new())
    } else {
        (bytes[start..end].to_vec(), idx[start..end].to_vec())
    }
}

fn extract_part_checked(record: &[u8], part: &RangePart) -> Result<Vec<u8>, String> {
    match &part.units {
        Units::Columns => Ok(slice_items(record, part.range, 1).unwrap_or_default()),
        Units::Words { sep } => Ok(extract_units(record, *sep, false, part.range)),
        Units::Fields { sep } => Ok(extract_units(record, *sep, true, part.range)),
        Units::JsonField { path } => match lookup_json_field_bytes(record, path) {
            Ok(Some(v)) => Ok(crate::json_row::display_json_value(&v)),
            Ok(None) => Ok(Vec::new()),
            Err(e) => Err(e),
        },
    }
}

fn extract_units(record: &[u8], sep: u8, keep_empty: bool, range: ColRange) -> Vec<u8> {
    let spans = unit_spans(record, sep, keep_empty);
    if spans.is_empty() {
        return Vec::new();
    }
    let Some((a, b)) = resolve_range(range, spans.len()) else {
        return Vec::new();
    };
    if a >= b || a >= spans.len() {
        return Vec::new();
    }
    let last = (b - 1).min(spans.len() - 1);
    let start = spans[a].0;
    let end = spans[last].1;
    if start >= end || start > record.len() {
        Vec::new()
    } else {
        record[start..end.min(record.len())].to_vec()
    }
}

/// Item spans `(start, end)` in `record`.
fn unit_spans(record: &[u8], sep: u8, keep_empty: bool) -> Vec<(usize, usize)> {
    if keep_empty {
        let mut spans = Vec::new();
        let mut start = 0usize;
        for (i, &b) in record.iter().enumerate() {
            if b == sep {
                spans.push((start, i));
                start = i + 1;
            }
        }
        spans.push((start, record.len()));
        spans
    } else {
        let mut spans = Vec::new();
        let mut i = 0;
        while i < record.len() {
            while i < record.len() && record[i] == sep {
                i += 1;
            }
            if i >= record.len() {
                break;
            }
            let start = i;
            while i < record.len() && record[i] != sep {
                i += 1;
            }
            spans.push((start, i));
        }
        spans
    }
}

fn slice_items(items: &[u8], range: ColRange, _item_len: usize) -> Option<Vec<u8>> {
    let n = items.len();
    let (a, b) = resolve_range(range, n)?;
    if a >= b || a >= n {
        return Some(Vec::new());
    }
    Some(items[a..b.min(n)].to_vec())
}

/// 0-based half-open `[start, end)` into a sequence of `n` items.
fn resolve_range(range: ColRange, n: usize) -> Option<(usize, usize)> {
    match range {
        ColRange::One(pos) => {
            let c = resolve_index(pos, n, true)?;
            if c == 0 || c > n {
                Some((c.saturating_sub(1).min(n), c.saturating_sub(1).min(n)))
            } else {
                Some((c - 1, c))
            }
        }
        ColRange::Span { start, end } => {
            let s = resolve_index(start, n, true)?;
            let e = resolve_index(end, n, false)?;
            if s == 0 || e == 0 {
                return Some((0, 0));
            }
            // Opposite ends: null if ending column is left of beginning.
            if e < s {
                return Some((0, 0));
            }
            let start_i = s.saturating_sub(1);
            let end_i = e.min(n);
            if start_i >= n {
                Some((n, n))
            } else {
                Some((start_i, end_i.max(start_i)))
            }
        }
        ColRange::Length { start, len } => {
            let s = resolve_index(start, n, true)?;
            if s == 0 || s > n {
                return Some((n, n));
            }
            let start_i = s - 1;
            let end_i = (start_i.saturating_add(len)).min(n);
            Some((start_i, end_i))
        }
    }
}

/// 1-based index. `from_start` chooses `*` as 1 vs `n`.
fn resolve_index(pos: Pos, n: usize, from_start: bool) -> Option<usize> {
    match pos {
        Pos::Star => {
            if from_start {
                Some(1)
            } else {
                Some(n)
            }
        }
        Pos::Signed(0) => Some(0),
        Pos::Signed(v) if v > 0 => Some(v as usize),
        Pos::Signed(v) => {
            // -1 → n, -2 → n-1
            let idx = n as i64 + i64::from(v) + 1;
            if idx < 1 {
                Some(0)
            } else {
                Some(idx as usize)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_all(words: &[&str]) -> InputRange {
        let args: Vec<String> = words.iter().map(|s| (*s).to_string()).collect();
        let mut i = 0;
        let r = parse_input_range(&args, &mut i).expect("range");
        assert_eq!(i, args.len(), "unconsumed {:?}", &args[i..]);
        r
    }

    #[test]
    fn column_one_and_span() {
        let rec = b"abcdef";
        assert_eq!(extract_input_range(rec, &parse_all(&["1"])), b"a");
        assert_eq!(extract_input_range(rec, &parse_all(&["2-4"])), b"bcd");
        assert_eq!(extract_input_range(rec, &parse_all(&["1-*"])), b"abcdef");
        assert_eq!(extract_input_range(rec, &parse_all(&["4.2"])), b"de");
        assert_eq!(extract_input_range(rec, &parse_all(&["-1"])), b"f");
        assert_eq!(extract_input_range(rec, &parse_all(&["-2;-1"])), b"ef");
        assert_eq!(extract_input_range(rec, &parse_all(&["1;-1"])), b"abcdef");
    }

    #[test]
    fn words_and_fields() {
        let rec = b"one  two three";
        assert_eq!(extract_input_range(rec, &parse_all(&["word", "2"])), b"two");
        assert_eq!(
            extract_input_range(rec, &parse_all(&["words", "1-2"])),
            b"one  two"
        );
        let rec = b"a\tb\t\tc";
        assert_eq!(extract_input_range(rec, &parse_all(&["field", "2"])), b"b");
        assert_eq!(extract_input_range(rec, &parse_all(&["f", "3"])), b"");
        assert_eq!(
            extract_input_range(b"a*b*c", &parse_all(&["fieldsep", "*", "field", "2"])),
            b"b"
        );
    }

    #[test]
    fn substring_of_word() {
        let rec = b"What a rum fellow.";
        let r = parse_all(&["substr", "2", "of", "word", "3"]);
        assert_eq!(extract_input_range(rec, &r), b"u");
        assert_eq!(input_range_positions(rec, &r), vec![8]);
    }

    #[test]
    fn positions_match_extracted_bytes() {
        let rec = b"abcdef";
        let r = parse_all(&["2-4"]);
        assert_eq!(input_range_positions(rec, &r), vec![1, 2, 3]);
        let rec = b"one  two three";
        let r = parse_all(&["word", "2"]);
        assert_eq!(input_range_positions(rec, &r), vec![5, 6, 7]);
    }

    #[test]
    fn elided_word_and_field_tokens() {
        let rec = b"Here is the first record";
        assert_eq!(extract_input_range(rec, &parse_all(&["w1"])), b"Here");
        assert_eq!(extract_input_range(rec, &parse_all(&["word2"])), b"is");
        assert_eq!(
            extract_input_range(rec, &parse_all(&["w2-4"])),
            b"is the first"
        );
        assert_eq!(
            extract_input_range(b"a*b*c", &parse_all(&["fs", "*", "f2"])),
            b"b"
        );
    }

    #[test]
    fn same_sign_end_before_start_is_an_error() {
        let args = vec!["5-3".to_string()];
        let mut i = 0;
        let err = parse_input_range(&args, &mut i).unwrap_err();
        assert!(err.contains("before the beginning"), "{err}");
        let args = vec!["word".to_string(), "4;2".to_string()];
        let mut i = 0;
        let err = parse_input_range(&args, &mut i).unwrap_err();
        assert!(err.contains("before the beginning"), "{err}");
    }

    #[test]
    fn locate_present_and_missing_columns() {
        let rec = b"abcdef";
        let loc = locate_input_range(rec, &parse_all(&["2-4"]));
        assert_eq!(
            loc,
            LocatedSpan {
                start: 1,
                end: 4,
                present: true
            }
        );
        let missing = locate_input_range(rec, &parse_all(&["10"]));
        assert!(!missing.present);
        assert!(!range_start_from_end(&parse_all(&["10"])));
        assert!(range_start_from_end(&parse_all(&["-10"])));
        assert!(range_start_from_end(&parse_all(&["-2;-1"])));
        let last = locate_input_range(rec, &parse_all(&["-1"]));
        assert_eq!(
            last,
            LocatedSpan {
                start: 5,
                end: 6,
                present: true
            }
        );
    }

    #[test]
    fn locate_empty_field_is_present() {
        let rec = b"a\tb\t\tc";
        let loc = locate_input_range(rec, &parse_all(&["field", "3"]));
        assert_eq!(
            loc,
            LocatedSpan {
                start: 4,
                end: 4,
                present: true
            }
        );
        let missing = locate_input_range(rec, &parse_all(&["field", "9"]));
        assert!(!missing.present);
    }

    #[test]
    fn locate_substring_maps_to_original() {
        let rec = b"What a rum fellow.";
        let loc = locate_input_range(rec, &parse_all(&["substr", "2", "of", "word", "3"]));
        assert_eq!(
            loc,
            LocatedSpan {
                start: 8,
                end: 9,
                present: true
            }
        );
        assert_eq!(&rec[loc.start..loc.end], b"u");
    }

    #[test]
    fn json_field_ref_extracts_typed_display() {
        let rec = br#"{"customer":"Ann","qty":3,"addr":{"city":"Oslo"}}"#;
        assert_eq!(extract_input_range(rec, &parse_all(&["$customer"])), b"Ann");
        assert_eq!(extract_input_range(rec, &parse_all(&["$qty"])), b"3");
        assert_eq!(
            extract_input_range(rec, &parse_all(&["$addr.city"])),
            b"Oslo"
        );
        assert_eq!(extract_input_range(rec, &parse_all(&["$missing"])), b"");
        assert!(extract_input_range_checked(b"hello", &parse_all(&["$qty"])).is_err());
        assert!(looks_like_input_range_start("$qty"));
        assert!(!looks_like_input_range_start("$"));
        let rec = br#"{"items":[{"sku":"NUT"},{"sku":"BOLT"}]}"#;
        assert_eq!(
            extract_input_range(rec, &parse_all(&["$items.0.sku"])),
            b"NUT"
        );
        assert_eq!(
            extract_input_range(rec, &parse_all(&["$items[1].sku"])),
            b"BOLT"
        );
        assert_eq!(extract_input_range(rec, &parse_all(&["$items.9"])), b"");
        assert!(looks_like_input_range_start("$items.0.sku"));
        assert!(looks_like_input_range_start("$items[0].sku"));
    }
}
