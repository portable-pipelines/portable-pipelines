//! HTTP — portable stage. One request as the first stage, or one per input record.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use pipe_core::{Record, StageCtx, StreamId};
use pipe_net::{
    header_is_sensitive, Client, Header, HeaderValue, HttpError, HttpRequest, HttpResponse, Job,
    JobResult, Method, Redactor, Secret, Worker,
};
use serde_json::{Map, Value};

use crate::json_row::{
    display_json_value, lookup_json_path, parse_field_path, parse_json_field_ref, parse_json_object,
    set_json_path, write_json_object, FieldSeg,
};
use crate::missing_field::{missing_field_message, MissingJsonField};

#[derive(Clone, Debug)]
pub struct HttpSpec {
    pub method: Method,
    pub url: Option<String>,
    pub body: BodySpec,
    pub json: bool,
    pub output: OutputMode,
    pub headers: Vec<Header>,
    pub ok_codes: Vec<u16>,
    pub timeout: Duration,
    pub retry: u32,
    pub parallel: usize,
    pub limit: Option<u64>,
    #[allow(dead_code)]
    pub write: bool,
}

#[derive(Clone, Debug)]
pub enum BodySpec {
    Default,
    Record,
    Field(Vec<FieldSeg>, String),
}

#[derive(Clone, Debug)]
pub enum OutputMode {
    Body,
    Lines,
    Envelope,
    Into(Vec<FieldSeg>, String),
}

pub fn http(args: Vec<String>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| match parse_http(&args) {
        Ok(spec) => run_http(ctx, spec),
        Err(e) => ctx.fail(format!("HTTP: {e}")),
    })
}

pub fn check_http(args: &[String]) -> Result<(), String> {
    parse_http(args).map(|_| ())
}

pub fn parse_http(args: &[String]) -> Result<HttpSpec, String> {
    let mut i = 0;
    let mut method = Method::Get;
    if let Some(tok) = args.first() {
        if let Some(m) = Method::parse(tok) {
            method = m;
            i = 1;
        }
    }

    let mut url = None;
    let mut body = BodySpec::Default;
    let mut json = false;
    let mut output = OutputMode::Body;
    let mut headers = Vec::new();
    let mut ok_codes = Vec::new();
    let mut timeout = Duration::from_secs(30);
    let mut retry = 0u32;
    let mut parallel = 1usize;
    let mut limit = None;
    let mut write = false;
    let mut saw_output = false;

    while i < args.len() {
        let u = args[i].to_ascii_uppercase();
        match u.as_str() {
            "BODY" => {
                i += 1;
                let tok = args.get(i).ok_or("BODY requires RECORD or a field")?;
                if tok.eq_ignore_ascii_case("RECORD") {
                    body = BodySpec::Record;
                    i += 1;
                } else {
                    let (path, spelled) = field_token(tok)?;
                    body = BodySpec::Field(path, spelled);
                    i += 1;
                }
            }
            "JSON" => {
                json = true;
                i += 1;
            }
            "INTO" => {
                if saw_output {
                    return Err("INTO, ENVELOPE, and LINES cannot be combined".into());
                }
                i += 1;
                let tok = args.get(i).ok_or("INTO requires a field")?;
                let (path, spelled) = field_token(tok)?;
                output = OutputMode::Into(path, spelled);
                saw_output = true;
                i += 1;
            }
            "ENVELOPE" => {
                if saw_output {
                    return Err("INTO, ENVELOPE, and LINES cannot be combined".into());
                }
                output = OutputMode::Envelope;
                saw_output = true;
                i += 1;
            }
            "LINES" => {
                if saw_output {
                    return Err("INTO, ENVELOPE, and LINES cannot be combined".into());
                }
                output = OutputMode::Lines;
                saw_output = true;
                i += 1;
            }
            "HEADER" => {
                i += 1;
                let name = args
                    .get(i)
                    .ok_or("HEADER requires a name and a value")?
                    .clone();
                i += 1;
                let next = args.get(i).ok_or("HEADER requires a name and a value")?;
                if next.eq_ignore_ascii_case("ENV") {
                    i += 1;
                    let var = args
                        .get(i)
                        .ok_or("HEADER ENV requires an environment variable name")?;
                    headers.push(Header {
                        name: name.clone(),
                        value: HeaderValue::Env(Secret::from_env(var.clone())),
                    });
                    i += 1;
                } else {
                    if header_is_sensitive(&name) {
                        return Err(literal_secret_message(&name));
                    }
                    headers.push(Header {
                        name,
                        value: HeaderValue::Literal(next.clone()),
                    });
                    i += 1;
                }
            }
            "BEARER" => {
                i += 1;
                let next = args.get(i).ok_or("BEARER requires ENV and a variable")?;
                if !next.eq_ignore_ascii_case("ENV") {
                    return Err(
                        "a literal bearer token is not allowed; use BEARER ENV variable".into(),
                    );
                }
                i += 1;
                let var = args
                    .get(i)
                    .ok_or("BEARER ENV requires an environment variable name")?;
                headers.push(Header {
                    name: "Authorization".into(),
                    value: HeaderValue::Env(Secret::from_env(var.clone())),
                });
                i += 1;
            }
            "OK" => {
                i += 1;
                let mut n = 0;
                while i < args.len() {
                    if let Ok(code) = args[i].parse::<u16>() {
                        ok_codes.push(code);
                        n += 1;
                        i += 1;
                    } else {
                        break;
                    }
                }
                if n == 0 {
                    return Err("OK requires one or more status codes".into());
                }
            }
            "TIMEOUT" => {
                i += 1;
                let n = parse_positive(args.get(i), "TIMEOUT")?;
                timeout = Duration::from_secs(n);
                i += 1;
            }
            "RETRY" => {
                i += 1;
                retry = parse_u32(args.get(i), "RETRY")?;
                i += 1;
            }
            "PARALLEL" => {
                i += 1;
                let n = parse_positive(args.get(i), "PARALLEL")?;
                parallel = n as usize;
                i += 1;
            }
            "LIMIT" => {
                i += 1;
                limit = Some(parse_positive(args.get(i), "LIMIT")?);
                i += 1;
            }
            "WRITE" => {
                write = true;
                i += 1;
            }
            "AUTH" => {
                return Err("AUTH AZURE is not implemented".into());
            }
            "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" => {
                return Err(format!(
                    "HTTP method {} must be the first operand",
                    args[i]
                ));
            }
            _ => {
                if url.is_some() {
                    return Err(format!("unrecognized operand {}", args[i]));
                }
                if looks_like_keyword(&u) {
                    return Err(format!("unrecognized operand {}", args[i]));
                }
                url = Some(args[i].clone());
                i += 1;
            }
        }
    }

    if method == Method::Delete && !write {
        return Err(
            "DELETE requires the WRITE keyword (add WRITE to confirm you want to delete)"
                .into(),
        );
    }
    if matches!(output, OutputMode::Lines) && json {
        return Err("LINES cannot be combined with JSON".into());
    }

    Ok(HttpSpec {
        method,
        url,
        body,
        json,
        output,
        headers,
        ok_codes,
        timeout,
        retry,
        parallel,
        limit,
        write,
    })
}

fn looks_like_keyword(u: &str) -> bool {
    matches!(
        u,
        "BODY"
            | "JSON"
            | "INTO"
            | "ENVELOPE"
            | "LINES"
            | "HEADER"
            | "BEARER"
            | "OK"
            | "TIMEOUT"
            | "RETRY"
            | "PARALLEL"
            | "LIMIT"
            | "WRITE"
            | "AUTH"
            | "ENV"
            | "RECORD"
    )
}

fn literal_secret_message(name: &str) -> String {
    format!(
        "a literal value for {name} is not allowed; use HEADER {name} ENV variable"
    )
}

fn field_token(tok: &str) -> Result<(Vec<FieldSeg>, String), String> {
    if let Some(path) = parse_json_field_ref(tok) {
        return Ok((path, tok.to_string()));
    }
    if let Some(path) = parse_field_path(tok) {
        return Ok((path, format!("${tok}")));
    }
    Err(format!("not a field name: {tok}"))
}

fn parse_positive(tok: Option<&String>, name: &str) -> Result<u64, String> {
    let tok = tok.ok_or_else(|| format!("{name} requires a positive number"))?;
    let n: u64 = tok
        .parse()
        .map_err(|_| format!("{name} requires a positive number"))?;
    if n == 0 {
        return Err(format!("{name} requires a positive number"));
    }
    Ok(n)
}

fn parse_u32(tok: Option<&String>, name: &str) -> Result<u32, String> {
    let tok = tok.ok_or_else(|| format!("{name} requires a number"))?;
    tok.parse()
        .map_err(|_| format!("{name} requires a number"))
}

struct Pending {
    input: Record,
    url: String,
}

fn run_http(ctx: &mut StageCtx, spec: HttpSpec) {
    for stream in ctx.connected_inputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("HTTP: only the primary input may be connected");
            return;
        }
    }
    let first = !ctx.input_connected(StreamId::PRIMARY);
    if first && spec.url.is_none() {
        ctx.fail("HTTP: a url is required when HTTP is the first stage");
        return;
    }
    if first && matches!(spec.output, OutputMode::Into(_, _)) {
        ctx.fail("HTTP: INTO needs an input record");
        return;
    }

    let parallel = if ctx.debug_stepping() {
        1
    } else {
        spec.parallel
    };
    let client = Client::new(spec.timeout);
    let worker = Worker::start(client, parallel, spec.retry);

    let mut next_seq = 0u64;
    let mut next_emit = 0u64;
    let mut in_flight = 0usize;
    let mut sent = 0u64;
    let mut eof = first;
    let mut first_sent = false;
    let mut pending: HashMap<u64, Pending> = HashMap::new();
    let mut results: HashMap<u64, Result<(HttpResponse, Redactor), HttpError>> = HashMap::new();

    if first {
        match build_job(ctx, &spec, &Record::empty(), next_seq) {
            Ok(Some((job, meta))) => {
                if worker.submit(job).is_err() {
                    ctx.fail("HTTP: worker closed");
                    worker.cancel();
                    return;
                }
                pending.insert(next_seq, meta);
                next_seq += 1;
                in_flight += 1;
                sent += 1;
                first_sent = true;
                eof = true;
            }
            Ok(None) => {
                worker.cancel();
                return;
            }
            Err(e) => {
                ctx.fail(format!("HTTP: {e}"));
                worker.cancel();
                return;
            }
        }
    }

    loop {
        let cap = if ctx.debug_stepping() { 1 } else { spec.parallel };

        while !eof && in_flight < cap && spec.limit.map(|n| sent < n).unwrap_or(true) {
            if !ctx.output_connected(StreamId::PRIMARY)
                && !ctx.output_connected(StreamId::SECONDARY)
            {
                if ctx.input_connected(StreamId::PRIMARY) {
                    ctx.short_input();
                }
                worker.cancel();
                return;
            }
            ctx.select_input(StreamId::PRIMARY);
            match ctx.read() {
                Ok(Some(rec)) => match build_job(ctx, &spec, &rec, next_seq) {
                    Ok(Some((job, meta))) => {
                        if worker.submit(job).is_err() {
                            ctx.fail("HTTP: worker closed");
                            worker.cancel();
                            return;
                        }
                        pending.insert(next_seq, meta);
                        next_seq += 1;
                        in_flight += 1;
                        sent += 1;
                    }
                    Ok(None) => {
                        worker.cancel();
                        return;
                    }
                    Err(e) => {
                        ctx.fail(format!("HTTP: {e}"));
                        worker.cancel();
                        return;
                    }
                },
                Ok(None) => {
                    eof = true;
                    break;
                }
                Err(_) => {
                    worker.cancel();
                    return;
                }
            }
        }

        if first && !first_sent {
            worker.cancel();
            return;
        }

        while let Some(JobResult { seq, result }) = worker.try_recv() {
            results.insert(seq, result);
        }

        let mut progressed = false;
        while let Some(result) = results.remove(&next_emit) {
            let meta = pending.remove(&next_emit).expect("pending meta");
            next_emit += 1;
            in_flight = in_flight.saturating_sub(1);
            progressed = true;
            if !emit_result(ctx, &spec, meta, result) {
                worker.cancel();
                return;
            }
        }

        let done_submitting = eof || spec.limit.map(|n| sent >= n).unwrap_or(false);
        if done_submitting && in_flight == 0 {
            if ctx.input_connected(StreamId::PRIMARY) && !eof {
                ctx.select_input(StreamId::PRIMARY);
                ctx.short_input();
            }
            worker.cancel();
            return;
        }
        if !progressed {
            // Park on a short deadline so other stages keep running. Do not use
            // wait_helper: the GUI treats that as a Python/REXX helper.
            let deadline = Instant::now() + Duration::from_millis(1);
            if ctx.wait_until(deadline).is_err() {
                worker.cancel();
                return;
            }
        }
    }
}

fn build_job(
    ctx: &mut StageCtx,
    spec: &HttpSpec,
    rec: &Record,
    seq: u64,
) -> Result<Option<(Job, Pending)>, String> {
    let url = match &spec.url {
        Some(template) => interpolate_url(ctx, template, rec)?,
        None => rec.to_string_lossy().trim().to_string(),
    };
    if url.is_empty() {
        return Err("url is empty".into());
    }
    let body = match &spec.body {
        BodySpec::Default if spec.method.default_sends_body() => rec.as_bytes().to_vec(),
        BodySpec::Default => Vec::new(),
        BodySpec::Record => rec.as_bytes().to_vec(),
        BodySpec::Field(path, spelled) => field_bytes(ctx, rec, path, spelled)?,
    };
    let mut headers = spec.headers.clone();
    if !body.is_empty()
        && !headers
            .iter()
            .any(|h| h.name.eq_ignore_ascii_case("content-type"))
        && looks_like_json(&body)
    {
        headers.push(Header {
            name: "Content-Type".into(),
            value: HeaderValue::Literal("application/json".into()),
        });
    }
    Ok(Some((
        Job {
            seq,
            request: HttpRequest {
                method: spec.method,
                url: url.clone(),
                headers,
                body,
            },
        },
        Pending {
            input: rec.clone(),
            url,
        },
    )))
}

fn looks_like_json(body: &[u8]) -> bool {
    let t = std::str::from_utf8(body)
        .ok()
        .map(str::trim_start)
        .unwrap_or("");
    t.starts_with('{') || t.starts_with('[')
}

fn field_bytes(
    ctx: &mut StageCtx,
    rec: &Record,
    path: &[FieldSeg],
    spelled: &str,
) -> Result<Vec<u8>, String> {
    let obj = parse_json_object(rec.as_bytes())?;
    match lookup_json_path(&obj, path)? {
        Some(v) => Ok(display_json_value(v)),
        None => {
            let present = obj
                .as_object()
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();
            ctx.note(missing_field_message(
                "HTTP",
                ctx.origin_stage(),
                &MissingJsonField {
                    spelled: spelled.to_string(),
                    present,
                },
            ));
            Ok(Vec::new())
        }
    }
}

fn interpolate_url(ctx: &mut StageCtx, template: &str, rec: &Record) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after
            .find('}')
            .ok_or_else(|| "unclosed { in url".to_string())?;
        let name = &after[..end];
        let value = if name == "record" {
            rec.to_string_lossy()
        } else if let Some(path) = parse_json_field_ref(name) {
            field_display(ctx, rec, &path, name)?
        } else {
            return Err(format!("unrecognized placeholder {{{name}}}"));
        };
        out.push_str(&percent_encode(&value));
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn field_display(
    ctx: &mut StageCtx,
    rec: &Record,
    path: &[FieldSeg],
    spelled: &str,
) -> Result<String, String> {
    let obj = parse_json_object(rec.as_bytes())?;
    match lookup_json_path(&obj, path)? {
        Some(v) => Ok(String::from_utf8_lossy(&display_json_value(v)).into_owned()),
        None => {
            let present = obj
                .as_object()
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();
            ctx.note(missing_field_message(
                "HTTP",
                ctx.origin_stage(),
                &MissingJsonField {
                    spelled: spelled.to_string(),
                    present,
                },
            ));
            Ok(String::new())
        }
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn is_ok_status(spec: &HttpSpec, status: u16) -> bool {
    (200..300).contains(&status) || spec.ok_codes.contains(&status)
}

fn emit_result(
    ctx: &mut StageCtx,
    spec: &HttpSpec,
    meta: Pending,
    result: Result<(HttpResponse, Redactor), HttpError>,
) -> bool {
    match result {
        Ok((resp, redactor)) => {
            if is_ok_status(spec, resp.status) {
                write_success(ctx, spec, &meta, resp, &redactor)
            } else {
                let msg = format!(
                    "HTTP: {} {} returned {}",
                    spec.method.as_str(),
                    redactor.redact(&meta.url),
                    resp.status
                );
                write_failure(
                    ctx,
                    spec,
                    &meta,
                    Some(resp.status),
                    &msg,
                    &redactor,
                )
            }
        }
        Err(err) => {
            let redactor = Redactor::new();
            let msg = format!("HTTP: {}", err.message);
            write_failure(ctx, spec, &meta, err.status, &msg, &redactor)
        }
    }
}

fn write_success(
    ctx: &mut StageCtx,
    spec: &HttpSpec,
    meta: &Pending,
    resp: HttpResponse,
    redactor: &Redactor,
) -> bool {
    if !ctx.output_connected(StreamId::PRIMARY) {
        if ctx.input_connected(StreamId::PRIMARY) {
            ctx.short_input();
        }
        return false;
    }
    ctx.select_output(StreamId::PRIMARY);
    let records = match success_records(spec, meta, resp, redactor) {
        Ok(r) => r,
        Err(e) => {
            return write_failure(ctx, spec, meta, None, &format!("HTTP: {e}"), redactor);
        }
    };
    for rec in records {
        let rec = Record::from(redactor.redact_bytes(rec.as_bytes()));
        if ctx.write(rec).is_err() {
            return false;
        }
    }
    true
}

fn success_records(
    spec: &HttpSpec,
    meta: &Pending,
    resp: HttpResponse,
    redactor: &Redactor,
) -> Result<Vec<Record>, String> {
    match &spec.output {
        OutputMode::Lines => {
            let text = String::from_utf8_lossy(&resp.body);
            Ok(text.lines().map(Record::from).collect())
        }
        OutputMode::Envelope => {
            let env = envelope_value(spec, &resp, redactor)?;
            Ok(vec![Record::from(write_json_object(&env)?)])
        }
        OutputMode::Into(path, _spelled) => {
            let mut obj = parse_json_object(meta.input.as_bytes())?;
            let added = response_value(spec, &resp)?;
            set_json_path(&mut obj, path, added, true)?;
            Ok(vec![Record::from(write_json_object(&obj)?)])
        }
        OutputMode::Body => {
            if spec.json {
                let v = parse_json_body(&resp.body)?;
                if !v.is_object() {
                    return Err("response body is not a JSON object".into());
                }
                Ok(vec![Record::from(write_json_object(&v)?)])
            } else {
                Ok(vec![Record::from(resp.body)])
            }
        }
    }
}

fn response_value(spec: &HttpSpec, resp: &HttpResponse) -> Result<Value, String> {
    if spec.json {
        parse_json_body(&resp.body)
    } else {
        Ok(Value::String(
            String::from_utf8_lossy(&resp.body).into_owned(),
        ))
    }
}

fn parse_json_body(body: &[u8]) -> Result<Value, String> {
    let text = std::str::from_utf8(body).map_err(|_| "response body is not valid JSON")?;
    serde_json::from_str(text.trim()).map_err(|_| "response body is not valid JSON".to_string())
}

fn envelope_value(
    spec: &HttpSpec,
    resp: &HttpResponse,
    redactor: &Redactor,
) -> Result<Value, String> {
    let mut map = Map::new();
    map.insert("url".into(), Value::String(redactor.redact(&resp.url)));
    map.insert("status".into(), Value::Number(resp.status.into()));
    let mut headers = Map::new();
    for (k, v) in &resp.headers {
        headers.insert(k.clone(), Value::String(v.clone()));
    }
    map.insert("headers".into(), Value::Object(headers));
    let body = if spec.json {
        parse_json_body(&resp.body)?
    } else {
        Value::String(String::from_utf8_lossy(&resp.body).into_owned())
    };
    map.insert("body".into(), body);
    let ms = resp.elapsed.as_millis() as u64;
    map.insert("ms".into(), Value::Number(ms.into()));
    Ok(Value::Object(map))
}

fn write_failure(
    ctx: &mut StageCtx,
    spec: &HttpSpec,
    meta: &Pending,
    status: Option<u16>,
    message: &str,
    redactor: &Redactor,
) -> bool {
    let message = redactor.redact(message);
    if ctx.output_connected(StreamId::SECONDARY) {
        ctx.select_output(StreamId::SECONDARY);
        let rec = failure_record(meta, status, &message, redactor);
        ctx.write(rec).is_ok()
    } else {
        let _ = spec;
        ctx.fail(message);
        false
    }
}

fn failure_record(
    meta: &Pending,
    status: Option<u16>,
    message: &str,
    redactor: &Redactor,
) -> Record {
    let mut map = Map::new();
    let input = match parse_json_object(meta.input.as_bytes()) {
        Ok(v) => v,
        Err(_) => Value::String(redactor.redact(&meta.input.to_string_lossy())),
    };
    map.insert("input".into(), input);
    map.insert("url".into(), Value::String(redactor.redact(&meta.url)));
    match status {
        Some(s) => map.insert("status".into(), Value::Number(s.into())),
        None => map.insert("status".into(), Value::Null),
    };
    map.insert("error".into(), Value::String(message.to_string()));
    let json = serde_json::to_string(&Value::Object(map)).unwrap_or_else(|_| {
        format!(r#"{{"error":"{}"}}"#, message.replace('"', "'"))
    });
    Record::from(redactor.redact(&json))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_get_url() {
        let s = parse_http(&["get".into(), "https://example.com/x".into()]).unwrap();
        assert_eq!(s.method, Method::Get);
        assert_eq!(s.url.as_deref(), Some("https://example.com/x"));
    }

    #[test]
    fn delete_requires_write() {
        let err = parse_http(&["delete".into(), "https://example.com/x".into()]).unwrap_err();
        assert!(err.contains("WRITE"), "{err}");
        let s = parse_http(&[
            "delete".into(),
            "https://example.com/x".into(),
            "write".into(),
        ])
        .unwrap();
        assert!(s.write);
    }

    #[test]
    fn literal_authorization_rejected() {
        let err = parse_http(&[
            "get".into(),
            "https://example.com".into(),
            "header".into(),
            "Authorization".into(),
            "Bearer".into(),
            "abc".into(),
        ])
        .unwrap_err();
        assert!(err.contains("ENV"), "{err}");
    }

    #[test]
    fn percent_encodes_space() {
        assert_eq!(percent_encode("a b"), "a%20b");
    }
}
