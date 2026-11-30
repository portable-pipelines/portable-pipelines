//! UNTAG, HTMLDECODE, and HTMLENCODE — portable HTML text stages.
//!
//! Records are bytes. Markup and character references are ASCII, so scanning
//! for `<`, `>`, `&`, quotes, and apostrophes leaves UTF-8 sequences intact.
//! Other bytes, including non-UTF-8 bytes, are copied through.

use pipe_core::{Record, StageCtx, StreamId};

use crate::common::matches_abbrev;
use crate::html_entities::lookup_named;

pub fn untag(args: Vec<String>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| match parse_blank_flag("UNTAG", &args) {
        Ok(blank) => run_untag(ctx, blank),
        Err(e) => ctx.fail(format!("UNTAG: {e}")),
    })
}

pub fn htmldecode(args: Vec<String>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| match parse_blank_flag("HTMLDECODE", &args) {
        Ok(blank) => run_map(ctx, "HTMLDECODE", |rec| decode_record(rec, blank)),
        Err(e) => ctx.fail(format!("HTMLDECODE: {e}")),
    })
}

pub fn htmlencode(args: Vec<String>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| match parse_no_operands("HTMLENCODE", &args) {
        Ok(()) => run_map(ctx, "HTMLENCODE", encode_record),
        Err(e) => ctx.fail(format!("HTMLENCODE: {e}")),
    })
}

pub fn check_untag(args: &[String]) -> Result<(), String> {
    parse_blank_flag("UNTAG", args).map(|_| ())
}

pub fn check_htmldecode(args: &[String]) -> Result<(), String> {
    parse_blank_flag("HTMLDECODE", args).map(|_| ())
}

pub fn check_htmlencode(args: &[String]) -> Result<(), String> {
    parse_no_operands("HTMLENCODE", args)
}

fn parse_blank_flag(_verb: &str, args: &[String]) -> Result<bool, String> {
    let mut blank = false;
    for arg in args {
        let u = arg.to_ascii_uppercase();
        if matches_abbrev(&u, "BLANK", 5) {
            if blank {
                return Err(format!("unexpected operand {arg}"));
            }
            blank = true;
        } else {
            return Err(format!("unrecognized operand {arg}"));
        }
    }
    Ok(blank)
}

fn parse_no_operands(_verb: &str, args: &[String]) -> Result<(), String> {
    if let Some(arg) = args.first() {
        return Err(format!("unexpected operand {arg}"));
    }
    Ok(())
}

fn reject_extra_inputs(ctx: &mut StageCtx, verb: &str) -> bool {
    for stream in ctx.connected_inputs() {
        if stream.0 > StreamId::PRIMARY.0 {
            ctx.fail(format!(
                "{verb}: no input stream other than the primary may be connected"
            ));
            return true;
        }
    }
    false
}

fn short_if_no_output(ctx: &mut StageCtx) -> bool {
    if ctx.output_connected(StreamId::PRIMARY) {
        return false;
    }
    ctx.select_input(StreamId::PRIMARY);
    ctx.short_input();
    true
}

fn run_map(ctx: &mut StageCtx, verb: &str, mut f: impl FnMut(&[u8]) -> Vec<u8>) {
    if reject_extra_inputs(ctx, verb) {
        return;
    }
    if short_if_no_output(ctx) {
        return;
    }
    ctx.select_input(StreamId::PRIMARY);
    ctx.select_output(StreamId::PRIMARY);
    loop {
        if !ctx.output_connected(StreamId::PRIMARY) {
            return;
        }
        if ctx.input_record_ready(StreamId::PRIMARY) {
            let Some(rec) = ctx.peek() else {
                continue;
            };
            let out = f(rec.as_bytes());
            if ctx.write(Record::from(out)).is_err() {
                return;
            }
            let _ = ctx.read();
            continue;
        }
        if ctx.input_at_eof(StreamId::PRIMARY) {
            return;
        }
        if ctx.wait_any_input(&[StreamId::PRIMARY]).is_err() {
            return;
        }
    }
}

fn run_untag(ctx: &mut StageCtx, blank: bool) {
    if reject_extra_inputs(ctx, "UNTAG") {
        return;
    }
    if short_if_no_output(ctx) {
        return;
    }
    ctx.select_input(StreamId::PRIMARY);
    ctx.select_output(StreamId::PRIMARY);
    let mut state = UntagState::new(blank);
    loop {
        if !ctx.output_connected(StreamId::PRIMARY) {
            return;
        }
        if ctx.input_record_ready(StreamId::PRIMARY) {
            let Some(rec) = ctx.peek() else {
                continue;
            };
            let out = state.feed(rec.as_bytes());
            if ctx.write(Record::from(out)).is_err() {
                return;
            }
            let _ = ctx.read();
            continue;
        }
        if ctx.input_at_eof(StreamId::PRIMARY) {
            return;
        }
        if ctx.wait_any_input(&[StreamId::PRIMARY]).is_err() {
            return;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DropKind {
    Script,
    Style,
}

impl DropKind {
    fn name(self) -> &'static [u8] {
        match self {
            DropKind::Script => b"script",
            DropKind::Style => b"style",
        }
    }

    fn from_tag_name(name: &[u8]) -> Option<Self> {
        if eq_ignore_ascii_case(name, b"script") {
            Some(DropKind::Script)
        } else if eq_ignore_ascii_case(name, b"style") {
            Some(DropKind::Style)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DropSub {
    Content,
    AfterLt,
    AfterLtSlash,
    Name { matched: usize },
    SkipToGt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Text,
    AfterLt,
    Tag { quote: Option<u8> },
    Bang,
    BangDash,
    Comment { dashes: u8 },
    Pi,
    Drop { kind: DropKind, sub: DropSub },
}

struct UntagState {
    mode: Mode,
    blank: bool,
    tag_name: Vec<u8>,
    name_done: bool,
    leading_slash: bool,
    trailing_slash: bool,
}

impl UntagState {
    fn new(blank: bool) -> Self {
        Self {
            mode: Mode::Text,
            blank,
            tag_name: Vec::new(),
            name_done: false,
            leading_slash: false,
            trailing_slash: false,
        }
    }

    fn reset_tag(&mut self) {
        self.tag_name.clear();
        self.name_done = false;
        self.leading_slash = false;
        self.trailing_slash = false;
    }

    fn emit_blank(&self, out: &mut Vec<u8>) {
        if self.blank {
            out.push(b' ');
        }
    }

    fn finish_tag(&mut self, out: &mut Vec<u8>) {
        let drop = if self.leading_slash || self.trailing_slash {
            None
        } else {
            DropKind::from_tag_name(&self.tag_name)
        };
        self.emit_blank(out);
        if let Some(kind) = drop {
            self.mode = Mode::Drop {
                kind,
                sub: DropSub::Content,
            };
        } else {
            self.mode = Mode::Text;
        }
        self.reset_tag();
    }

    fn start_tag(&mut self, first: u8) {
        self.reset_tag();
        if first == b'/' {
            self.leading_slash = true;
            self.mode = Mode::Tag { quote: None };
            return;
        }
        self.tag_name.push(first.to_ascii_lowercase());
        self.mode = Mode::Tag { quote: None };
    }

    fn feed(&mut self, input: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(input.len());
        let mut i = 0;
        while i < input.len() {
            let b = input[i];
            match self.mode {
                Mode::Text => {
                    if b == b'<' {
                        self.mode = Mode::AfterLt;
                        i += 1;
                    } else {
                        out.push(b);
                        i += 1;
                    }
                }
                Mode::AfterLt => {
                    if is_markup_start(b) {
                        match b {
                            b'!' => {
                                self.mode = Mode::Bang;
                                i += 1;
                            }
                            b'?' => {
                                self.mode = Mode::Pi;
                                i += 1;
                            }
                            _ => {
                                self.start_tag(b);
                                i += 1;
                            }
                        }
                    } else {
                        out.push(b'<');
                        self.mode = Mode::Text;
                    }
                }
                Mode::Tag { quote } => {
                    if let Some(q) = quote {
                        if b == q {
                            self.mode = Mode::Tag { quote: None };
                        }
                        i += 1;
                    } else if b == b'"' || b == b'\'' {
                        self.mode = Mode::Tag { quote: Some(b) };
                        self.name_done = true;
                        i += 1;
                    } else if b == b'>' {
                        i += 1;
                        self.finish_tag(&mut out);
                    } else {
                        if b == b'/' {
                            self.trailing_slash = true;
                            self.name_done = true;
                        } else if !self.name_done {
                            if is_name_char(b) {
                                self.tag_name.push(b.to_ascii_lowercase());
                            } else {
                                self.name_done = true;
                            }
                        }
                        i += 1;
                    }
                }
                Mode::Bang => {
                    if b == b'-' {
                        self.mode = Mode::BangDash;
                    } else if b == b'>' {
                        self.emit_blank(&mut out);
                        self.mode = Mode::Text;
                    } else {
                        self.mode = Mode::Pi;
                    }
                    i += 1;
                }
                Mode::BangDash => {
                    if b == b'-' {
                        self.mode = Mode::Comment { dashes: 0 };
                    } else if b == b'>' {
                        self.emit_blank(&mut out);
                        self.mode = Mode::Text;
                    } else {
                        self.mode = Mode::Pi;
                    }
                    i += 1;
                }
                Mode::Comment { dashes } => {
                    if b == b'-' {
                        let next = dashes.saturating_add(1).min(2);
                        self.mode = Mode::Comment { dashes: next };
                    } else if b == b'>' && dashes >= 2 {
                        self.emit_blank(&mut out);
                        self.mode = Mode::Text;
                    } else {
                        self.mode = Mode::Comment { dashes: 0 };
                    }
                    i += 1;
                }
                Mode::Pi => {
                    if b == b'>' {
                        self.emit_blank(&mut out);
                        self.mode = Mode::Text;
                    }
                    i += 1;
                }
                Mode::Drop { kind, sub } => {
                    match step_drop(kind, sub, b) {
                        DropDone => {
                            self.emit_blank(&mut out);
                            self.mode = Mode::Text;
                        }
                        DropCont(sub) => {
                            self.mode = Mode::Drop { kind, sub };
                        }
                    }
                    i += 1;
                }
            }
        }
        out
    }
}

enum DropStep {
    Cont(DropSub),
    Done,
}

use DropStep::{Cont as DropCont, Done as DropDone};

fn step_drop(kind: DropKind, sub: DropSub, b: u8) -> DropStep {
    let name = kind.name();
    match sub {
        DropSub::Content => {
            if b == b'<' {
                DropCont(DropSub::AfterLt)
            } else {
                DropCont(DropSub::Content)
            }
        }
        DropSub::AfterLt => {
            if b == b'/' {
                DropCont(DropSub::AfterLtSlash)
            } else if b == b'<' {
                DropCont(DropSub::AfterLt)
            } else {
                DropCont(DropSub::Content)
            }
        }
        DropSub::AfterLtSlash => {
            if name.first().is_some_and(|c| b.to_ascii_lowercase() == *c) {
                DropCont(DropSub::Name { matched: 1 })
            } else if b == b'<' {
                DropCont(DropSub::AfterLt)
            } else {
                DropCont(DropSub::Content)
            }
        }
        DropSub::Name { matched } => {
            if matched < name.len() {
                if b.to_ascii_lowercase() == name[matched] {
                    DropCont(DropSub::Name {
                        matched: matched + 1,
                    })
                } else if b == b'<' {
                    DropCont(DropSub::AfterLt)
                } else {
                    DropCont(DropSub::Content)
                }
            } else if is_name_char(b) {
                DropCont(DropSub::Content)
            } else if b == b'>' {
                DropDone
            } else {
                DropCont(DropSub::SkipToGt)
            }
        }
        DropSub::SkipToGt => {
            if b == b'>' {
                DropDone
            } else if b == b'<' {
                DropCont(DropSub::AfterLt)
            } else {
                DropCont(DropSub::SkipToGt)
            }
        }
    }
}

fn is_markup_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'/' || b == b'!' || b == b'?'
}

fn is_name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b':' || b == b'_'
}

fn eq_ignore_ascii_case(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

#[cfg(test)]
fn untag_record(input: &[u8], blank: bool) -> Vec<u8> {
    UntagState::new(blank).feed(input)
}

#[cfg(test)]
fn untag_records(records: &[&[u8]], blank: bool) -> Vec<Vec<u8>> {
    let mut state = UntagState::new(blank);
    records.iter().map(|r| state.feed(r)).collect()
}

pub(crate) fn decode_record(input: &[u8], nbsp_blank: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] != b'&' {
            out.push(input[i]);
            i += 1;
            continue;
        }
        match take_reference(&input[i..]) {
            Some((repl, n)) => {
                if nbsp_blank {
                    for c in repl.chars() {
                        if c == '\u{A0}' {
                            out.push(b' ');
                        } else {
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                        }
                    }
                } else {
                    out.extend_from_slice(repl.as_bytes());
                }
                i += n;
            }
            None => {
                out.push(b'&');
                i += 1;
            }
        }
    }
    out
}

/// When `input` starts with a well-formed character reference, return the
/// replacement and the number of input bytes consumed.
fn take_reference(input: &[u8]) -> Option<(String, usize)> {
    if input.first() != Some(&b'&') || input.len() < 3 {
        return None;
    }
    if input[1] == b'#' {
        return take_numeric(input);
    }
    let mut k = 1;
    while k < input.len() && input[k].is_ascii_alphanumeric() {
        k += 1;
    }
    if k == 1 || k >= input.len() || input[k] != b';' {
        return None;
    }
    let n = k + 1;
    let repl = lookup_named(&input[1..n])?;
    Some((repl.to_string(), n))
}

fn take_numeric(input: &[u8]) -> Option<(String, usize)> {
    // &#...; or &#x...; / &#X...;
    let mut k = 2;
    let hex = if k < input.len() && (input[k] == b'x' || input[k] == b'X') {
        k += 1;
        true
    } else {
        false
    };
    let mut n: u32 = 0;
    let mut digits = 0u32;
    while k < input.len() {
        let b = input[k];
        let digit = if hex {
            hex_val(b)
        } else if b.is_ascii_digit() {
            Some((b - b'0') as u32)
        } else {
            None
        };
        let Some(d) = digit else { break };
        digits += 1;
        n = n
            .saturating_mul(if hex { 16 } else { 10 })
            .saturating_add(d);
        k += 1;
        if digits > 8 {
            return None;
        }
    }
    if digits == 0 || k >= input.len() || input[k] != b';' {
        return None;
    }
    let ch = char::from_u32(n)?;
    Some((ch.to_string(), k + 1))
}

fn hex_val(b: u8) -> Option<u32> {
    match b {
        b'0'..=b'9' => Some((b - b'0') as u32),
        b'a'..=b'f' => Some((b - b'a' + 10) as u32),
        b'A'..=b'F' => Some((b - b'A' + 10) as u32),
        _ => None,
    }
}

fn encode_record(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    for &b in input {
        match b {
            b'&' => out.extend_from_slice(b"&amp;"),
            b'<' => out.extend_from_slice(b"&lt;"),
            b'>' => out.extend_from_slice(b"&gt;"),
            b'"' => out.extend_from_slice(b"&quot;"),
            b'\'' => out.extend_from_slice(b"&apos;"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }

    #[test]
    fn untag_nested_and_attributes() {
        let got = untag_record(b"<p class=\"x\">Hello <b>world</b></p>", false);
        assert_eq!(s(&got), "Hello world");
    }

    #[test]
    fn untag_quoted_greater_than() {
        let got = untag_record(br#"<div title="a>b">quoted</div>"#, false);
        assert_eq!(s(&got), "quoted");
        let got = untag_record(br#"<div title='a>b'>quoted</div>"#, false);
        assert_eq!(s(&got), "quoted");
    }

    #[test]
    fn untag_comment() {
        let got = untag_record(b"keep<!-- secret -->text", false);
        assert_eq!(s(&got), "keeptext");
    }

    #[test]
    fn untag_drops_script_and_style() {
        let got = untag_record(b"a<script>alert(1)</script>b<style>p{x}</style>c", false);
        assert_eq!(s(&got), "abc");
        let got = untag_record(b"a<SCRIPT type=\"text/javascript\">x</SCRIPT>b", false);
        assert_eq!(s(&got), "ab");
    }

    #[test]
    fn untag_blank_keeps_cells_apart() {
        let got = untag_record(b"<td>a</td><td>b</td>", true);
        assert_eq!(s(&got), " a  b ");
        let got = untag_record(b"<td>a</td><td>b</td>", false);
        assert_eq!(s(&got), "ab");
    }

    #[test]
    fn untag_tags_split_across_records() {
        let got = untag_records(&[b"<div title=\"a>", br#"b">hello</div>"#], false);
        assert_eq!(
            got.iter().map(|r| s(r)).collect::<Vec<_>>(),
            vec!["", "hello"]
        );
        let got = untag_records(&[b"<!-- hide", b" me -->keep"], false);
        assert_eq!(
            got.iter().map(|r| s(r)).collect::<Vec<_>>(),
            vec!["", "keep"]
        );
        let got = untag_records(&[b"<script>al", b"ert(1)</script>ok"], false);
        assert_eq!(got.iter().map(|r| s(r)).collect::<Vec<_>>(), vec!["", "ok"]);
    }

    #[test]
    fn untag_leaves_less_than_in_text() {
        let got = untag_record(b"a < b", false);
        assert_eq!(s(&got), "a < b");
    }

    #[test]
    fn decode_named_decimal_hex_and_unknown() {
        assert_eq!(
            s(&decode_record(b"&amp;&lt;&gt;&quot;&apos;", false)),
            "&<>\"'"
        );
        assert_eq!(s(&decode_record(b"&nbsp;", false)), "\u{A0}");
        assert_eq!(s(&decode_record(b"&#160;", false)), "\u{A0}");
        assert_eq!(s(&decode_record(b"&#xA0;", false)), "\u{A0}");
        assert_eq!(s(&decode_record(b"&#Xa0;", false)), "\u{A0}");
        assert_eq!(
            s(&decode_record(b"&copy; &ndash; &mdash; &rsquo;", false)),
            "© – — ’"
        );
        assert_eq!(
            s(&decode_record(b"&notanentity; &#; &#x; &amp", false)),
            "&notanentity; &#; &#x; &amp"
        );
        assert_eq!(s(&decode_record(b"&nbsp;", true)), " ");
        assert_eq!(s(&decode_record(b"&#160;", true)), " ");
    }

    #[test]
    fn decode_utf8_and_non_utf8_pass_through() {
        assert_eq!(
            decode_record("café &amp;".as_bytes(), false),
            "café &".as_bytes()
        );
        let mixed = [b'x', 0xff, b'&', b'a', b'm', b'p', b';'];
        assert_eq!(decode_record(&mixed, false), vec![b'x', 0xff, b'&']);
    }

    #[test]
    fn encode_five_ascii_and_pass_through_utf8() {
        assert_eq!(s(&encode_record(b"&<>\"'")), "&amp;&lt;&gt;&quot;&apos;");
        assert_eq!(encode_record("café".as_bytes()), "café".as_bytes());
        assert_eq!(encode_record(&[0xff]), vec![0xff]);
    }

    #[test]
    fn encode_decode_round_trip() {
        let original = "Fish & chips <tag> \"quotes\" 'apos' café";
        let encoded = encode_record(original.as_bytes());
        let decoded = decode_record(&encoded, false);
        assert_eq!(s(&decoded), original);
    }

    #[test]
    fn parse_operands() {
        assert!(parse_blank_flag("UNTAG", &[]).unwrap() == false);
        assert!(parse_blank_flag("UNTAG", &["blank".into()]).unwrap());
        assert!(parse_blank_flag("UNTAG", &["BLANK".into()]).unwrap());
        assert!(parse_blank_flag("UNTAG", &["nope".into()]).is_err());
        assert!(parse_no_operands("HTMLENCODE", &[]).is_ok());
        assert!(parse_no_operands("HTMLENCODE", &["x".into()]).is_err());
    }
}
