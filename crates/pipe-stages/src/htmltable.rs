//! HTMLTABLE — portable stage. HTML tables become records, one row each.

use pipe_core::{Record, StageCtx, StreamId};

use crate::common::{decode_dstring_text, is_delimited, matches_abbrev};
use crate::csv_stage::write_csv_row;
use crate::html::decode_record;
use crate::xrange::parse_xorc;

pub fn htmltable(args: Vec<String>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| match parse_htmltable(&args) {
        Ok(spec) => run_htmltable(ctx, spec),
        Err(e) => ctx.fail(format!("HTMLTABLE: {e}")),
    })
}

pub fn check_htmltable(args: &[String]) -> Result<(), String> {
    parse_htmltable(args).map(|_| ())
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct HtmlTableSpec {
    which: Which,
    containing: Option<String>,
    sep: Sep,
    noheader: bool,
    references: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    Nth(usize),
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sep {
    Byte(u8),
    Csv,
}

fn parse_htmltable(args: &[String]) -> Result<HtmlTableSpec, String> {
    let mut which = Which::Nth(1);
    let mut saw_which = false;
    let mut containing = None;
    let mut sep = Sep::Byte(b'\t');
    let mut saw_sep = false;
    let mut noheader = false;
    let mut references = false;
    let mut i = 0;
    while i < args.len() {
        let u = args[i].to_ascii_uppercase();
        if u.bytes().all(|b| b.is_ascii_digit()) && !u.is_empty() {
            if saw_which {
                return Err("table number and ALL cannot be combined".into());
            }
            let n: usize = u
                .parse()
                .map_err(|_| format!("invalid table number {}", args[i]))?;
            if n == 0 {
                return Err("table number must be 1 or larger".into());
            }
            which = Which::Nth(n);
            saw_which = true;
            i += 1;
        } else if u == "ALL" {
            if saw_which {
                return Err("table number and ALL cannot be combined".into());
            }
            which = Which::All;
            saw_which = true;
            i += 1;
        } else if matches_abbrev(&u, "CONTAINING", 7) {
            if containing.is_some() {
                return Err("CONTAINING was already specified".into());
            }
            i += 1;
            let tok = args
                .get(i)
                .ok_or("CONTAINING requires a delimited string")?;
            if !is_delimited(tok) {
                return Err("CONTAINING requires a delimited string".into());
            }
            containing = Some(decode_dstring_text(tok)?);
            i += 1;
        } else if u == "SEP" || matches_abbrev(&u, "SEPARATOR", 5) {
            if saw_sep {
                return Err("SEPARATOR, TAB, and CSV cannot be combined".into());
            }
            i += 1;
            let tok = args.get(i).ok_or("SEPARATOR requires an xorc")?;
            sep = Sep::Byte(parse_xorc(tok)?);
            saw_sep = true;
            i += 1;
        } else if u == "TAB" {
            if saw_sep {
                return Err("SEPARATOR, TAB, and CSV cannot be combined".into());
            }
            sep = Sep::Byte(b'\t');
            saw_sep = true;
            i += 1;
        } else if u == "CSV" {
            if saw_sep {
                return Err("SEPARATOR, TAB, and CSV cannot be combined".into());
            }
            sep = Sep::Csv;
            saw_sep = true;
            i += 1;
        } else if matches_abbrev(&u, "NOHEADER", 4) {
            if noheader {
                return Err(format!("unexpected operand {}", args[i]));
            }
            noheader = true;
            i += 1;
        } else if matches_abbrev(&u, "REFERENCES", 3) {
            if references {
                return Err(format!("unexpected operand {}", args[i]));
            }
            references = true;
            i += 1;
        } else {
            return Err(format!("unrecognized operand {}", args[i]));
        }
    }
    Ok(HtmlTableSpec {
        which,
        containing,
        sep,
        noheader,
        references,
    })
}

fn run_htmltable(ctx: &mut StageCtx, spec: HtmlTableSpec) {
    if reject_extra_inputs(ctx, "HTMLTABLE") {
        return;
    }
    if short_if_no_output(ctx) {
        return;
    }
    ctx.select_input(StreamId::PRIMARY);
    ctx.select_output(StreamId::PRIMARY);
    let mut buf = Vec::new();
    let mut first = true;
    loop {
        if ctx.input_record_ready(StreamId::PRIMARY) {
            let Some(rec) = ctx.peek() else {
                continue;
            };
            if !first {
                buf.push(b'\n');
            }
            first = false;
            buf.extend_from_slice(rec.as_bytes());
            let _ = ctx.read();
            continue;
        }
        if ctx.input_at_eof(StreamId::PRIMARY) {
            break;
        }
        if ctx.wait_any_input(&[StreamId::PRIMARY]).is_err() {
            return;
        }
    }
    let tables = extract_tables(&buf, spec.references);
    let selected = select_tables(tables, &spec);
    let mut wrote_any = false;
    for table in selected {
        let rows: Vec<Row> = table
            .rows
            .into_iter()
            .filter(|r| !(spec.noheader && r.is_header))
            .collect();
        if rows.is_empty() {
            continue;
        }
        if wrote_any {
            if ctx.write(Record::empty()).is_err() {
                return;
            }
        }
        wrote_any = true;
        for row in rows {
            let rec = format_row(&row.cells, spec.sep);
            if ctx.write(Record::from(rec)).is_err() {
                return;
            }
        }
    }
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

fn format_row(cells: &[String], sep: Sep) -> String {
    match sep {
        Sep::Csv => write_csv_row(&cells.iter().map(|s| s.as_str()).collect::<Vec<_>>()),
        Sep::Byte(b) => {
            let mut out = Vec::new();
            for (i, cell) in cells.iter().enumerate() {
                if i > 0 {
                    out.push(b);
                }
                out.extend_from_slice(cell.as_bytes());
            }
            String::from_utf8_lossy(&out).into_owned()
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Table {
    rows: Vec<Row>,
    search_text: String,
}

#[derive(Clone, Debug)]
struct Row {
    cells: Vec<String>,
    is_header: bool,
}

#[derive(Clone, Debug)]
struct SourceCell {
    text: String,
    is_th: bool,
    colspan: usize,
    rowspan: usize,
}

fn select_tables(tables: Vec<Table>, spec: &HtmlTableSpec) -> Vec<Table> {
    let filtered: Vec<Table> = match &spec.containing {
        None => tables,
        Some(needle) => tables
            .into_iter()
            .filter(|t| t.search_text.contains(needle))
            .collect(),
    };
    match spec.which {
        Which::All => filtered,
        Which::Nth(n) => filtered.into_iter().nth(n - 1).into_iter().collect(),
    }
}

fn extract_tables(input: &[u8], keep_refs: bool) -> Vec<Table> {
    let mut p = Parser::new(input);
    let mut tables = Vec::new();
    loop {
        match p.next_event() {
            None => break,
            Some(Event::Start { name, .. }) if name_is(&name, b"table") => {
                let (table, nested) = parse_table(&mut p, keep_refs);
                tables.push(table);
                tables.extend(nested);
            }
            Some(_) => {}
        }
    }
    tables
}

fn parse_table(p: &mut Parser, keep_refs: bool) -> (Table, Vec<Table>) {
    let mut nested = Vec::new();
    let mut caption = String::new();
    let mut source_rows: Vec<(Vec<SourceCell>, bool)> = Vec::new();
    let mut open_cells: Option<Vec<SourceCell>> = None;
    let mut open_cell: Option<CellBuf> = None;
    let mut in_thead = 0usize;
    let mut row_in_thead = false;

    loop {
        match p.next_event() {
            None => break,
            Some(Event::Start {
                name,
                attrs,
                self_closing,
            }) => {
                if name_is(&name, b"table") {
                    let (child, inner) = parse_table(p, keep_refs);
                    nested.push(child);
                    nested.extend(inner);
                } else if name_is(&name, b"caption") {
                    finish_cell(&mut open_cell, &mut open_cells);
                    caption = collect_text_until(p, b"caption", keep_refs);
                } else if name_is(&name, b"thead") {
                    finish_cell(&mut open_cell, &mut open_cells);
                    finish_row(&mut open_cells, &mut source_rows, row_in_thead);
                    in_thead += 1;
                    row_in_thead = true;
                } else if name_is(&name, b"tbody")
                    || name_is(&name, b"tfoot")
                    || name_is(&name, b"colgroup")
                {
                    finish_cell(&mut open_cell, &mut open_cells);
                    finish_row(&mut open_cells, &mut source_rows, row_in_thead);
                } else if name_is(&name, b"tr") {
                    finish_cell(&mut open_cell, &mut open_cells);
                    finish_row(&mut open_cells, &mut source_rows, row_in_thead);
                    open_cells = Some(Vec::new());
                    row_in_thead = in_thead > 0;
                } else if name_is(&name, b"td") || name_is(&name, b"th") {
                    finish_cell(&mut open_cell, &mut open_cells);
                    if open_cells.is_none() {
                        open_cells = Some(Vec::new());
                        row_in_thead = in_thead > 0;
                    }
                    let is_th = name_is(&name, b"th");
                    let colspan = span_attr(&attrs, b"colspan");
                    let rowspan = span_attr(&attrs, b"rowspan");
                    if self_closing {
                        push_source_cell(
                            &mut open_cells,
                            SourceCell {
                                text: String::new(),
                                is_th,
                                colspan,
                                rowspan,
                            },
                        );
                    } else {
                        open_cell = Some(CellBuf {
                            bytes: Vec::new(),
                            is_th,
                            colspan,
                            rowspan,
                            skip_sup: 0,
                        });
                    }
                } else if open_cell.is_some() {
                    feed_cell_start(p, open_cell.as_mut().unwrap(), &name, &attrs, keep_refs);
                }
            }
            Some(Event::End { name }) => {
                if name_is(&name, b"table") {
                    finish_cell(&mut open_cell, &mut open_cells);
                    finish_row(&mut open_cells, &mut source_rows, row_in_thead);
                    break;
                } else if name_is(&name, b"thead") {
                    finish_cell(&mut open_cell, &mut open_cells);
                    finish_row(&mut open_cells, &mut source_rows, row_in_thead);
                    in_thead = in_thead.saturating_sub(1);
                    row_in_thead = in_thead > 0;
                } else if name_is(&name, b"tbody") || name_is(&name, b"tfoot") {
                    finish_cell(&mut open_cell, &mut open_cells);
                    finish_row(&mut open_cells, &mut source_rows, row_in_thead);
                } else if name_is(&name, b"tr") {
                    finish_cell(&mut open_cell, &mut open_cells);
                    finish_row(&mut open_cells, &mut source_rows, row_in_thead);
                } else if name_is(&name, b"td") || name_is(&name, b"th") {
                    finish_cell(&mut open_cell, &mut open_cells);
                } else if let Some(cell) = open_cell.as_mut() {
                    feed_cell_end(cell, &name);
                }
            }
            Some(Event::Text(bytes)) => {
                if let Some(cell) = open_cell.as_mut() {
                    if cell.skip_sup == 0 {
                        cell.bytes.extend_from_slice(&bytes);
                    }
                }
            }
        }
    }

    let rows = expand_grid(source_rows);
    let mut search = caption;
    for row in &rows {
        for cell in &row.cells {
            if cell.is_empty() {
                continue;
            }
            if !search.is_empty() {
                search.push(' ');
            }
            search.push_str(cell);
        }
    }
    (
        Table {
            rows,
            search_text: search,
        },
        nested,
    )
}

struct CellBuf {
    bytes: Vec<u8>,
    is_th: bool,
    colspan: usize,
    rowspan: usize,
    skip_sup: usize,
}

fn feed_cell_start(
    p: &mut Parser,
    cell: &mut CellBuf,
    name: &[u8],
    attrs: &[(Vec<u8>, Vec<u8>)],
    keep_refs: bool,
) {
    if cell.skip_sup > 0 {
        if name_is(name, b"sup") {
            cell.skip_sup += 1;
        }
        return;
    }
    if name_is(name, b"br") {
        cell.bytes.push(b' ');
        return;
    }
    if name_is(name, b"sup") && !keep_refs && class_has(attrs, b"reference") {
        cell.skip_sup = 1;
        return;
    }
    if name_is(name, b"script") || name_is(name, b"style") {
        skip_until_end(p, name);
    }
}

fn feed_cell_end(cell: &mut CellBuf, name: &[u8]) {
    if cell.skip_sup > 0 && name_is(name, b"sup") {
        cell.skip_sup -= 1;
    }
}

fn finish_cell(open_cell: &mut Option<CellBuf>, open_cells: &mut Option<Vec<SourceCell>>) {
    let Some(cell) = open_cell.take() else {
        return;
    };
    let text = collapse_ws(&decode_record(&cell.bytes, true));
    push_source_cell(
        open_cells,
        SourceCell {
            text,
            is_th: cell.is_th,
            colspan: cell.colspan,
            rowspan: cell.rowspan,
        },
    );
}

fn push_source_cell(open_cells: &mut Option<Vec<SourceCell>>, cell: SourceCell) {
    match open_cells {
        Some(row) => row.push(cell),
        None => {
            *open_cells = Some(vec![cell]);
        }
    }
}

fn finish_row(
    open_cells: &mut Option<Vec<SourceCell>>,
    source_rows: &mut Vec<(Vec<SourceCell>, bool)>,
    in_thead: bool,
) {
    let Some(cells) = open_cells.take() else {
        return;
    };
    if cells.is_empty() {
        return;
    }
    let is_header = in_thead || cells.iter().all(|c| c.is_th);
    source_rows.push((cells, is_header));
}

fn expand_grid(source_rows: Vec<(Vec<SourceCell>, bool)>) -> Vec<Row> {
    let mut pending: Vec<Vec<Option<String>>> = Vec::new();
    let mut out = Vec::new();
    for (cells, is_header) in source_rows {
        let mut current = if pending.is_empty() {
            Vec::new()
        } else {
            pending.remove(0)
        };
        let mut col = 0usize;
        for cell in cells {
            col = next_free(&mut current, col);
            let colspan = cell.colspan.max(1);
            let rowspan = cell.rowspan.max(1);
            for c in 0..colspan {
                let text = if c == 0 {
                    cell.text.clone()
                } else {
                    String::new()
                };
                set_cell(&mut current, col + c, text.clone());
                for r in 1..rowspan {
                    if pending.len() < r {
                        pending.resize(r, Vec::new());
                    }
                    set_cell(&mut pending[r - 1], col + c, String::new());
                }
            }
            col += colspan;
        }
        let cells: Vec<String> = current.into_iter().map(|c| c.unwrap_or_default()).collect();
        out.push(Row { cells, is_header });
    }
    for leftover in pending {
        if leftover
            .iter()
            .all(|c| c.as_deref().unwrap_or("").is_empty())
        {
            continue;
        }
        let cells: Vec<String> = leftover
            .into_iter()
            .map(|c| c.unwrap_or_default())
            .collect();
        out.push(Row {
            cells,
            is_header: false,
        });
    }
    out
}

fn next_free(row: &[Option<String>], mut col: usize) -> usize {
    while col < row.len() && row[col].is_some() {
        col += 1;
    }
    col
}

fn set_cell(row: &mut Vec<Option<String>>, col: usize, text: String) {
    if row.len() <= col {
        row.resize(col + 1, None);
    }
    row[col] = Some(text);
}

fn collect_text_until(p: &mut Parser, end_name: &[u8], keep_refs: bool) -> String {
    let mut bytes = Vec::new();
    let mut skip_sup = 0usize;
    loop {
        match p.next_event() {
            None => break,
            Some(Event::End { name }) if name_is(&name, end_name) => {
                if skip_sup == 0 {
                    break;
                }
                if name_is(&name, b"sup") {
                    skip_sup -= 1;
                }
            }
            Some(Event::Start { name, attrs, .. }) => {
                if skip_sup > 0 {
                    if name_is(&name, b"sup") {
                        skip_sup += 1;
                    }
                    continue;
                }
                if name_is(&name, b"br") {
                    bytes.push(b' ');
                } else if name_is(&name, b"sup") && !keep_refs && class_has(&attrs, b"reference") {
                    skip_sup = 1;
                } else if name_is(&name, b"script") || name_is(&name, b"style") {
                    skip_until_end(p, &name);
                }
            }
            Some(Event::End { name }) => {
                if skip_sup > 0 && name_is(&name, b"sup") {
                    skip_sup -= 1;
                }
            }
            Some(Event::Text(t)) => {
                if skip_sup == 0 {
                    bytes.extend_from_slice(&t);
                }
            }
        }
    }
    collapse_ws(&decode_record(&bytes, true))
}

fn skip_until_end(p: &mut Parser, name: &[u8]) {
    let mut depth = 1usize;
    loop {
        match p.next_event() {
            None => return,
            Some(Event::Start { name: n, .. }) if name_is(&n, name) => depth += 1,
            Some(Event::End { name: n }) if name_is(&n, name) => {
                depth -= 1;
                if depth == 0 {
                    return;
                }
            }
            Some(_) => {}
        }
    }
}

fn span_attr(attrs: &[(Vec<u8>, Vec<u8>)], key: &[u8]) -> usize {
    let Some((_, v)) = attrs.iter().find(|(k, _)| eq_ignore_ascii_case(k, key)) else {
        return 1;
    };
    let s = std::str::from_utf8(v).unwrap_or("").trim();
    let n: usize = s.parse().unwrap_or(1);
    n.max(1)
}

fn class_has(attrs: &[(Vec<u8>, Vec<u8>)], token: &[u8]) -> bool {
    let Some((_, v)) = attrs
        .iter()
        .find(|(k, _)| eq_ignore_ascii_case(k, b"class"))
    else {
        return false;
    };
    v.split(|b| b.is_ascii_whitespace())
        .any(|part| eq_ignore_ascii_case(part, token))
}

fn collapse_ws(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes);
    let mut out = String::new();
    let mut in_space = false;
    for c in s.chars() {
        if c.is_whitespace() || c == '\u{A0}' {
            in_space = true;
            continue;
        }
        if in_space && !out.is_empty() {
            out.push(' ');
        }
        in_space = false;
        out.push(c);
    }
    out
}

fn name_is(name: &[u8], want: &[u8]) -> bool {
    eq_ignore_ascii_case(name, want)
}

fn eq_ignore_ascii_case(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

#[derive(Debug)]
enum Event {
    Start {
        name: Vec<u8>,
        attrs: Vec<(Vec<u8>, Vec<u8>)>,
        self_closing: bool,
    },
    End {
        name: Vec<u8>,
    },
    Text(Vec<u8>),
}

struct Parser<'a> {
    input: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a [u8]) -> Self {
        Self { input, pos: 0 }
    }

    fn next_event(&mut self) -> Option<Event> {
        loop {
            if self.pos >= self.input.len() {
                return None;
            }
            if self.input[self.pos] != b'<' {
                return Some(Event::Text(self.take_text()));
            }
            if let Some(ev) = self.take_markup() {
                if let Event::Start { name, .. } = &ev {
                    if name_is(name, b"script") || name_is(name, b"style") {
                        let kind = name.clone();
                        self.skip_raw_until(&kind);
                        continue;
                    }
                }
                return Some(ev);
            }
        }
    }

    fn take_text(&mut self) -> Vec<u8> {
        let start = self.pos;
        while self.pos < self.input.len() && self.input[self.pos] != b'<' {
            self.pos += 1;
        }
        self.input[start..self.pos].to_vec()
    }

    fn take_markup(&mut self) -> Option<Event> {
        let rest = &self.input[self.pos..];
        if rest.len() < 2 {
            self.pos += 1;
            return Some(Event::Text(b"<".to_vec()));
        }
        let next = rest[1];
        if !is_markup_start(next) {
            self.pos += 1;
            return Some(Event::Text(b"<".to_vec()));
        }
        if next == b'!' {
            self.skip_bang();
            return None;
        }
        if next == b'?' {
            self.skip_until_gt();
            return None;
        }
        self.pos += 1;
        let is_end = self.peek() == Some(b'/');
        if is_end {
            self.pos += 1;
        }
        let name = self.take_name();
        if name.is_empty() && !is_end {
            return Some(Event::Text(b"<".to_vec()));
        }
        let (attrs, self_closing) = self.take_attrs();
        if is_end {
            Some(Event::End { name })
        } else {
            Some(Event::Start {
                name,
                attrs,
                self_closing,
            })
        }
    }

    fn peek(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    fn take_name(&mut self) -> Vec<u8> {
        let start = self.pos;
        while self.pos < self.input.len() && is_name_char(self.input[self.pos]) {
            self.pos += 1;
        }
        let mut name = self.input[start..self.pos].to_vec();
        for b in &mut name {
            *b = b.to_ascii_lowercase();
        }
        name
    }

    fn take_attrs(&mut self) -> (Vec<(Vec<u8>, Vec<u8>)>, bool) {
        let mut attrs = Vec::new();
        let mut self_closing = false;
        loop {
            self.skip_ws();
            let Some(b) = self.peek() else { break };
            if b == b'>' {
                self.pos += 1;
                break;
            }
            if b == b'/' {
                self.pos += 1;
                self_closing = true;
                continue;
            }
            if b == b'"' || b == b'\'' {
                self.skip_quoted(b);
                continue;
            }
            let name = self.take_name();
            if name.is_empty() {
                self.pos += 1;
                continue;
            }
            self.skip_ws();
            let value = if self.peek() == Some(b'=') {
                self.pos += 1;
                self.skip_ws();
                self.take_attr_value()
            } else {
                Vec::new()
            };
            attrs.push((name, value));
        }
        (attrs, self_closing)
    }

    fn take_attr_value(&mut self) -> Vec<u8> {
        match self.peek() {
            Some(q @ (b'"' | b'\'')) => {
                self.pos += 1;
                let start = self.pos;
                while self.pos < self.input.len() && self.input[self.pos] != q {
                    self.pos += 1;
                }
                let v = self.input[start..self.pos].to_vec();
                if self.pos < self.input.len() {
                    self.pos += 1;
                }
                v
            }
            Some(_) => {
                let start = self.pos;
                while self.pos < self.input.len() {
                    let b = self.input[self.pos];
                    if b.is_ascii_whitespace() || b == b'>' || b == b'/' {
                        break;
                    }
                    self.pos += 1;
                }
                self.input[start..self.pos].to_vec()
            }
            None => Vec::new(),
        }
    }

    fn skip_quoted(&mut self, q: u8) {
        self.pos += 1;
        while self.pos < self.input.len() && self.input[self.pos] != q {
            self.pos += 1;
        }
        if self.pos < self.input.len() {
            self.pos += 1;
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.input.len() && self.input[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn skip_until_gt(&mut self) {
        while self.pos < self.input.len() {
            if self.input[self.pos] == b'>' {
                self.pos += 1;
                return;
            }
            self.pos += 1;
        }
    }

    fn skip_bang(&mut self) {
        let rest = &self.input[self.pos..];
        if rest.starts_with(b"<!--") {
            self.pos += 4;
            while self.pos + 2 < self.input.len() {
                if self.input[self.pos] == b'-'
                    && self.input[self.pos + 1] == b'-'
                    && self.input[self.pos + 2] == b'>'
                {
                    self.pos += 3;
                    return;
                }
                self.pos += 1;
            }
            self.pos = self.input.len();
            return;
        }
        self.skip_until_gt();
    }

    fn skip_raw_until(&mut self, name: &[u8]) {
        while self.pos < self.input.len() {
            if self.input[self.pos] != b'<' {
                self.pos += 1;
                continue;
            }
            let rest = &self.input[self.pos..];
            if rest.len() >= 2 && rest[1] == b'/' {
                let after = &rest[2..];
                if after.len() >= name.len() && eq_ignore_ascii_case(&after[..name.len()], name) {
                    let next = after.get(name.len()).copied().unwrap_or(b'>');
                    if !is_name_char(next) {
                        self.pos += 2 + name.len();
                        self.skip_until_gt();
                        return;
                    }
                }
            }
            self.pos += 1;
        }
    }
}

fn is_markup_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'/' || b == b'!' || b == b'?'
}

fn is_name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b':' || b == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(html: &str, extra: &[&str]) -> Vec<Vec<String>> {
        let spec =
            parse_htmltable(&extra.iter().map(|s| (*s).to_string()).collect::<Vec<_>>()).unwrap();
        let tables = extract_tables(html.as_bytes(), spec.references);
        let selected = select_tables(tables, &spec);
        let mut out = Vec::new();
        let mut first_table = true;
        for table in selected {
            let rows: Vec<Row> = table
                .rows
                .into_iter()
                .filter(|r| !(spec.noheader && r.is_header))
                .collect();
            if rows.is_empty() {
                continue;
            }
            if !first_table {
                out.push(vec![String::new()]);
            }
            first_table = false;
            for row in rows {
                out.push(row.cells);
            }
        }
        out
    }

    fn s(rows: &[&[&str]]) -> Vec<Vec<String>> {
        rows.iter()
            .map(|row| row.iter().map(|c| (*c).to_string()).collect())
            .collect()
    }

    fn lines(html: &str, extra: &[&str]) -> Vec<String> {
        let spec =
            parse_htmltable(&extra.iter().map(|s| (*s).to_string()).collect::<Vec<_>>()).unwrap();
        let tables = extract_tables(html.as_bytes(), spec.references);
        let selected = select_tables(tables, &spec);
        let mut out = Vec::new();
        let mut wrote = false;
        for table in selected {
            let rows: Vec<Row> = table
                .rows
                .into_iter()
                .filter(|r| !(spec.noheader && r.is_header))
                .collect();
            if rows.is_empty() {
                continue;
            }
            if wrote {
                out.push(String::new());
            }
            wrote = true;
            for row in rows {
                out.push(format_row(&row.cells, spec.sep));
            }
        }
        out
    }

    #[test]
    fn first_table_default() {
        let html = "<table><tr><td>a</td><td>b</td></tr></table>\
                    <table><tr><td>c</td></tr></table>";
        assert_eq!(cells(html, &[]), s(&[&["a", "b"]]));
        assert_eq!(cells(html, &["2"]), s(&[&["c"]]));
        assert_eq!(
            lines(html, &["ALL"]),
            vec!["a\tb".to_string(), String::new(), "c".to_string()]
        );
    }

    #[test]
    fn containing_picks_matching_table() {
        let html = "<table><caption>Nordic</caption><tr><td>Oslo</td></tr></table>\
                    <table><caption>Other</caption><tr><td>Leeds</td></tr></table>";
        assert_eq!(cells(html, &["CONTAINING", "/Other/"]), s(&[&["Leeds"]]));
        assert_eq!(cells(html, &["CONTAINING", "/Nordic/"]), s(&[&["Oslo"]]));
        assert_eq!(
            cells(html, &["CONTAINING", "/missing/"]),
            Vec::<Vec<String>>::new()
        );
    }

    #[test]
    fn th_and_td_and_noheader() {
        let html = "<table><thead><tr><th>City</th><th>Country</th></tr></thead>\
                    <tbody><tr><th>1</th><td>Oslo</td></tr></tbody></table>";
        assert_eq!(cells(html, &[]), s(&[&["City", "Country"], &["1", "Oslo"]]));
        assert_eq!(cells(html, &["NOHEADER"]), s(&[&["1", "Oslo"]]));
    }

    #[test]
    fn th_only_row_outside_thead_is_header() {
        let html = "<table><tr><th>City</th><th>Land</th></tr>\
                    <tr><td>Oslo</td><td>Norway</td></tr></table>";
        assert_eq!(cells(html, &["NOHEADER"]), s(&[&["Oslo", "Norway"]]));
    }

    #[test]
    fn nested_inline_tags_and_entities() {
        let html = "<table><tr><td><a href=\"/x\">Fish &amp; chips</a></td>\
                    <td>Oslo&nbsp;Norway</td></tr></table>";
        assert_eq!(cells(html, &[]), s(&[&["Fish & chips", "Oslo Norway"]]));
    }

    #[test]
    fn drops_reference_footnotes_unless_kept() {
        let html = "<table><tr><td>2025<sup class=\"reference\"><a href=\"#n\">[1]</a></sup> est.</td></tr></table>";
        assert_eq!(cells(html, &[]), s(&[&["2025 est."]]));
        assert_eq!(cells(html, &["REFERENCES"]), s(&[&["2025[1] est."]]));
    }

    #[test]
    fn br_becomes_a_blank() {
        let html = "<table><tr><td>Oslo<br>Norway</td></tr></table>";
        assert_eq!(cells(html, &[]), s(&[&["Oslo Norway"]]));
    }

    #[test]
    fn colspan_pads_empty_cells() {
        let html = "<table><tr><td colspan=\"2\">wide</td><td>c</td></tr>\
                    <tr><td>a</td><td>b</td><td>c</td></tr></table>";
        assert_eq!(cells(html, &[]), s(&[&["wide", "", "c"], &["a", "b", "c"]]));
    }

    #[test]
    fn rowspan_leaves_empty_slots() {
        let html = "<table><tr><td rowspan=\"2\">r</td><td>a</td></tr>\
                    <tr><td>b</td></tr></table>";
        assert_eq!(cells(html, &[]), s(&[&["r", "a"], &["", "b"]]));
    }

    #[test]
    fn nested_table_is_its_own_table() {
        let html = "<table><tr><td>outer<table><tr><td>inner</td></tr></table></td>\
                    <td>side</td></tr></table>";
        assert_eq!(cells(html, &[]), s(&[&["outer", "side"]]));
        assert_eq!(cells(html, &["2"]), s(&[&["inner"]]));
        assert_eq!(
            lines(html, &["ALL"]),
            vec![
                "outer\tside".to_string(),
                String::new(),
                "inner".to_string()
            ]
        );
    }

    #[test]
    fn markup_spanning_records_joins_with_newline() {
        let joined = "<table><tr><td>Os\nlo</td></tr></table>";
        assert_eq!(cells(joined, &[]), s(&[&["Os lo"]]));
    }

    #[test]
    fn script_and_style_are_ignored() {
        let html = "<table><tr><td>a<script>x</script>b<style>y</style></td></tr></table>";
        assert_eq!(cells(html, &[]), s(&[&["ab"]]));
    }

    #[test]
    fn csv_quotes_comma_and_quote() {
        let html = "<table><tr><td>Ann</td><td>x,y</td><td>say \"hi\"</td></tr></table>";
        assert_eq!(
            lines(html, &["CSV"]),
            vec!["Ann,\"x,y\",\"say \"\"hi\"\"\"".to_string()]
        );
    }

    #[test]
    fn separator_at_sign() {
        let html = "<table><tr><td>a</td><td>b</td></tr></table>";
        assert_eq!(lines(html, &["SEPARATOR", "@"]), vec!["a@b".to_string()]);
    }

    #[test]
    fn whitespace_trim_and_collapse() {
        let html = "<table><tr><td>  Oslo   \n  Norway  </td></tr></table>";
        assert_eq!(cells(html, &[]), s(&[&["Oslo Norway"]]));
    }

    #[test]
    fn parse_rejects_bad_operands() {
        assert!(parse_htmltable(&["0".into()]).is_err());
        assert!(parse_htmltable(&["ALL".into(), "2".into()]).is_err());
        assert!(parse_htmltable(&["CSV".into(), "TAB".into()]).is_err());
        assert!(parse_htmltable(&["CONTAINING".into()]).is_err());
        assert!(parse_htmltable(&["nope".into()]).is_err());
        assert!(parse_htmltable(&["SEP".into(), "09".into()]).is_ok());
        assert!(parse_htmltable(&["CONTAIN".into(), "/Rank/".into()]).is_ok());
        assert_eq!(parse_htmltable(&[]).unwrap().sep, Sep::Byte(b'\t'));
    }
}
