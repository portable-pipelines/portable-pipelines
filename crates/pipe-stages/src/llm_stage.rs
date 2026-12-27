//! LLM — portable stage. One chat completion as the first stage, or one per
//! input record. OpenAI, Azure OpenAI, Ollama, and OpenRouter share the
//! OpenAI-compatible chat completions API.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use pipe_core::{Record, StageCtx, StreamId};
use pipe_net::{
    CallBudget, Client, Header, HeaderValue, HttpError, HttpRequest, HttpResponse, Job, JobResult,
    Method, Redactor, Secret, Worker,
};
use serde_json::{json, Map, Value};

use crate::common::{decode_dstring_text, is_delimited};
use crate::json_row::{
    display_json_value, lookup_json_path, parse_field_path, parse_json_field_ref,
    parse_json_object, record_from_json_object, set_json_path, FieldSeg,
};
use crate::missing_field::{missing_field_message, MissingJsonField};

const DEFAULT_TIMEOUT_SECS: u64 = 60;
const DEFAULT_LIMIT: u64 = 1000;
/// First-stage `json`: OpenAI-compatible JSON mode requires a top-level object,
/// so we ask for a `records` array and unwrap it.
const JSON_SYSTEM_FIRST: &str = concat!(
    "Reply with JSON only. Put every generated object in a top-level array ",
    "named records, as {\"records\":[{...}, ...]}. For a single object, use ",
    "{\"records\":[{...}]}. Do not wrap the reply in markdown."
);
const JSON_SYSTEM_MIDDLE: &str =
    "Reply with JSON only. Use a single JSON object. Do not wrap the reply in markdown.";

const PROVIDERS_HINT: &str = "openai, azure, ollama, or openrouter";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    OpenAi,
    Azure,
    Ollama,
    OpenRouter,
}

impl Provider {
    fn as_str(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Azure => "azure",
            Self::Ollama => "ollama",
            Self::OpenRouter => "openrouter",
        }
    }

    fn default_key_var(self) -> Option<&'static str> {
        match self {
            Self::OpenAi => Some("OPENAI_API_KEY"),
            Self::Azure => Some("AZURE_OPENAI_API_KEY"),
            Self::Ollama => None,
            Self::OpenRouter => Some("OPENROUTER_API_KEY"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct LlmSpec {
    pub provider: Provider,
    pub model: String,
    pub prompt: String,
    pub system: Option<String>,
    pub json: bool,
    pub into: Option<(Vec<FieldSeg>, String)>,
    pub key_env: Option<String>,
    pub endpoint: Option<String>,
    pub timeout: Duration,
    pub retry: u32,
    pub parallel: usize,
    pub limit: u64,
}

pub fn llm(args: Vec<String>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| match parse_llm(&args) {
        Ok(spec) => run_llm(ctx, spec),
        Err(e) => ctx.fail(format!("LLM: {e}")),
    })
}

pub fn check_llm(args: &[String]) -> Result<(), String> {
    parse_llm(args).map(|_| ())
}

pub fn parse_llm(args: &[String]) -> Result<LlmSpec, String> {
    if args.is_empty() {
        return Err(format!(
            "provider:model is required ({PROVIDERS_HINT}, then a colon, then the model)"
        ));
    }
    let (provider, model) = parse_target(&args[0])?;
    let prompt_tok = args
        .get(1)
        .ok_or("a delimited prompt is required (for example /text/)")?;
    if !is_delimited(prompt_tok) {
        return Err("a delimited prompt is required (for example /text/)".into());
    }
    let prompt = decode_dstring_text(prompt_tok)?;

    let mut system = None;
    let mut json = false;
    let mut into = None;
    let mut key_env = None;
    let mut endpoint = None;
    let mut timeout = Duration::from_secs(DEFAULT_TIMEOUT_SECS);
    let mut retry = 0u32;
    let mut parallel = 1usize;
    let mut limit = DEFAULT_LIMIT;
    let mut i = 2;
    while i < args.len() {
        let u = args[i].to_ascii_uppercase();
        match u.as_str() {
            "JSON" => {
                if json {
                    return Err("JSON was already specified".into());
                }
                json = true;
                i += 1;
            }
            "INTO" => {
                if into.is_some() {
                    return Err("INTO was already specified".into());
                }
                i += 1;
                let tok = args.get(i).ok_or("INTO requires a field")?;
                let (path, spelled) = field_token(tok)?;
                into = Some((path, spelled));
                i += 1;
            }
            "SYSTEM" => {
                if system.is_some() {
                    return Err("SYSTEM was already specified".into());
                }
                i += 1;
                let tok = args.get(i).ok_or("SYSTEM requires a delimited string")?;
                if !is_delimited(tok) {
                    return Err("SYSTEM requires a delimited string (for example /text/)".into());
                }
                system = Some(decode_dstring_text(tok)?);
                i += 1;
            }
            "KEY" | "TOKEN" => {
                if key_env.is_some() {
                    return Err("KEY or TOKEN was already specified".into());
                }
                let kind = u;
                i += 1;
                let next = args
                    .get(i)
                    .ok_or_else(|| format!("{kind} requires ENV and a variable"))?;
                if !next.eq_ignore_ascii_case("ENV") {
                    return Err(format!(
                        "a literal {kind} is not allowed; use {kind} ENV variable"
                    ));
                }
                i += 1;
                let var = args
                    .get(i)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("{kind} ENV requires an environment variable name"))?;
                key_env = Some(var.clone());
                i += 1;
            }
            "ENDPOINT" => {
                if endpoint.is_some() {
                    return Err("ENDPOINT was already specified".into());
                }
                i += 1;
                let url = args
                    .get(i)
                    .filter(|s| !s.is_empty())
                    .ok_or("ENDPOINT requires a url")?;
                if url.eq_ignore_ascii_case("ENV") {
                    return Err(
                        "ENDPOINT takes a url, not ENV; put the host in the specification".into(),
                    );
                }
                endpoint = Some(url.clone());
                i += 1;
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
                limit = parse_positive(args.get(i), "LIMIT")?;
                i += 1;
            }
            _ => {
                return Err(format!("unrecognized operand {}", args[i]));
            }
        }
    }

    Ok(LlmSpec {
        provider,
        model,
        prompt,
        system,
        json,
        into,
        key_env,
        endpoint,
        timeout,
        retry,
        parallel,
        limit,
    })
}

fn parse_target(tok: &str) -> Result<(Provider, String), String> {
    let Some((prov, model)) = tok.split_once(':') else {
        return Err(format!(
            "provider:model is required ({PROVIDERS_HINT}, then a colon, then the model)"
        ));
    };
    if model.is_empty() {
        return Err("a model name is required after the colon".into());
    }
    let provider = match prov.to_ascii_lowercase().as_str() {
        "openai" => Provider::OpenAi,
        "azure" => Provider::Azure,
        "ollama" => Provider::Ollama,
        "openrouter" => Provider::OpenRouter,
        other => {
            return Err(format!("unknown provider {other}; use {PROVIDERS_HINT}"));
        }
    };
    Ok((provider, model.to_string()))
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
    tok.parse().map_err(|_| format!("{name} requires a number"))
}

struct Pending {
    input: Record,
    url: String,
}

fn run_llm(ctx: &mut StageCtx, spec: LlmSpec) {
    for stream in ctx.connected_inputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("LLM: only the primary input may be connected");
            return;
        }
    }
    let first = !ctx.input_connected(StreamId::PRIMARY);
    if first && spec.into.is_some() {
        ctx.fail("LLM: INTO needs an input record");
        return;
    }

    let parallel = if ctx.debug_stepping() {
        1
    } else {
        spec.parallel
    };
    let budget = CallBudget::new(spec.limit);
    let client = Client::new(spec.timeout);
    let worker = Worker::start_with_budget(client, parallel, spec.retry, Some(budget.clone()));

    let mut next_seq = 0u64;
    let mut next_emit = 0u64;
    let mut in_flight = 0usize;
    let mut eof = first;
    let mut first_sent = false;
    let mut limit_hit = false;
    let mut pending: HashMap<u64, Pending> = HashMap::new();
    let mut results: HashMap<u64, Result<(HttpResponse, Redactor), HttpError>> = HashMap::new();

    if first {
        match consume_and_build(ctx, &spec, &budget, &Record::empty(), next_seq) {
            Ok(Submit::Job(job, meta)) => {
                if worker.submit(job).is_err() {
                    ctx.fail("LLM: worker closed");
                    worker.cancel();
                    return;
                }
                pending.insert(next_seq, meta);
                next_seq += 1;
                in_flight += 1;
                first_sent = true;
                eof = true;
            }
            Ok(Submit::Limit) => {
                ctx.fail(limit_message(spec.limit));
                worker.cancel();
                return;
            }
            Err(e) => {
                ctx.fail(format!("LLM: {e}"));
                worker.cancel();
                return;
            }
        }
    }

    loop {
        let cap = if ctx.debug_stepping() {
            1
        } else {
            spec.parallel
        };

        while !eof && !limit_hit && in_flight < cap {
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
                Ok(Some(rec)) => match consume_and_build(ctx, &spec, &budget, &rec, next_seq) {
                    Ok(Submit::Job(job, meta)) => {
                        if worker.submit(job).is_err() {
                            ctx.fail("LLM: worker closed");
                            worker.cancel();
                            return;
                        }
                        pending.insert(next_seq, meta);
                        next_seq += 1;
                        in_flight += 1;
                    }
                    Ok(Submit::Limit) => {
                        limit_hit = true;
                        break;
                    }
                    Err(e) => {
                        ctx.fail(format!("LLM: {e}"));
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
            match emit_result(ctx, &spec, first, meta, result) {
                Emit::Stop => {
                    worker.cancel();
                    return;
                }
                Emit::Limit => limit_hit = true,
                Emit::Continue => {}
            }
        }

        if (eof || limit_hit) && in_flight == 0 {
            worker.cancel();
            if limit_hit {
                // The last reply still sits in the one-record slot. Wait until
                // the consumer takes it; fail() would abort before that read.
                wait_outputs_consumed(ctx);
                ctx.fail(limit_message(spec.limit));
            }
            return;
        }
        if !progressed {
            let deadline = Instant::now() + Duration::from_millis(1);
            if ctx.wait_until(deadline).is_err() {
                worker.cancel();
                return;
            }
        }
    }
}

enum Submit {
    Job(Job, Pending),
    Limit,
}

fn limit_message(limit: u64) -> String {
    format!("LLM: LIMIT {limit} reached; another model call would be needed")
}

fn wait_outputs_consumed(ctx: &mut StageCtx) {
    for stream in [StreamId::PRIMARY, StreamId::SECONDARY] {
        if ctx.output_connected(stream) {
            ctx.select_output(stream);
            if ctx.wait_output().is_err() {
                return;
            }
        }
    }
}

fn consume_and_build(
    ctx: &mut StageCtx,
    spec: &LlmSpec,
    budget: &CallBudget,
    rec: &Record,
    seq: u64,
) -> Result<Submit, String> {
    if budget.try_consume().is_err() {
        return Ok(Submit::Limit);
    }
    build_job(ctx, spec, rec, seq).map(|(job, meta)| Submit::Job(job, meta))
}

fn build_job(
    ctx: &mut StageCtx,
    spec: &LlmSpec,
    rec: &Record,
    seq: u64,
) -> Result<(Job, Pending), String> {
    let user = interpolate_prompt(ctx, spec, rec)?;
    let url = completions_url(spec)?;
    let mut headers = auth_headers(spec);
    if !headers
        .iter()
        .any(|h| h.name.eq_ignore_ascii_case("content-type"))
    {
        headers.push(Header {
            name: "Content-Type".into(),
            value: HeaderValue::Literal("application/json".into()),
        });
    }
    let first = !ctx.input_connected(StreamId::PRIMARY);
    let body = request_body(spec, &user, first)?;
    Ok((
        Job {
            seq,
            request: HttpRequest {
                method: Method::Post,
                url: url.clone(),
                headers,
                body,
            },
        },
        Pending {
            input: rec.clone(),
            url,
        },
    ))
}

fn completions_url(spec: &LlmSpec) -> Result<String, String> {
    let raw = match &spec.endpoint {
        Some(e) => e.clone(),
        None => match spec.provider {
            Provider::OpenAi => "https://api.openai.com/v1".into(),
            Provider::Ollama => "http://localhost:11434/v1".into(),
            Provider::OpenRouter => "https://openrouter.ai/api/v1".into(),
            Provider::Azure => {
                let e = std::env::var("AZURE_OPENAI_ENDPOINT").map_err(|_| {
                    "environment variable AZURE_OPENAI_ENDPOINT is not set".to_string()
                })?;
                azure_v1_root(&e)
            }
        },
    };
    Ok(join_chat_completions(&raw))
}

fn azure_v1_root(endpoint: &str) -> String {
    let e = endpoint.trim().trim_end_matches('/');
    if e.ends_with("/chat/completions") || e.ends_with("/openai/v1") || e.ends_with("/v1") {
        e.to_string()
    } else {
        format!("{e}/openai/v1")
    }
}

fn join_chat_completions(base: &str) -> String {
    let e = base.trim().trim_end_matches('/');
    if e.ends_with("/chat/completions") {
        e.to_string()
    } else {
        format!("{e}/chat/completions")
    }
}

fn auth_headers(spec: &LlmSpec) -> Vec<Header> {
    let var = spec.key_env.clone().or_else(|| {
        if spec.endpoint.is_some() {
            None
        } else {
            spec.provider.default_key_var().map(str::to_string)
        }
    });
    let Some(var) = var else {
        return Vec::new();
    };
    let header = match spec.provider {
        Provider::Azure => Header {
            name: "api-key".into(),
            value: HeaderValue::Env(Secret::from_env(var)),
        },
        Provider::OpenAi | Provider::Ollama | Provider::OpenRouter => Header {
            name: "Authorization".into(),
            value: HeaderValue::BearerEnv(Secret::from_env(var)),
        },
    };
    vec![header]
}

fn request_body(spec: &LlmSpec, user: &str, first: bool) -> Result<Vec<u8>, String> {
    let mut messages = Vec::new();
    if let Some(sys) = combined_system(spec, first) {
        messages.push(json!({"role": "system", "content": sys}));
    }
    messages.push(json!({"role": "user", "content": user}));
    let mut body = json!({
        "model": spec.model,
        "messages": messages,
    });
    if spec.json {
        body["response_format"] = json!({"type": "json_object"});
    }
    serde_json::to_vec(&body).map_err(|e| format!("cannot write request JSON ({e})"))
}

fn combined_system(spec: &LlmSpec, first: bool) -> Option<String> {
    let json_sys = if spec.json {
        Some(if first {
            JSON_SYSTEM_FIRST
        } else {
            JSON_SYSTEM_MIDDLE
        })
    } else {
        None
    };
    match (&spec.system, json_sys) {
        (Some(s), Some(j)) => Some(format!("{s}\n{j}")),
        (Some(s), None) => Some(s.clone()),
        (None, Some(j)) => Some(j.to_string()),
        (None, None) => None,
    }
}

fn interpolate_prompt(ctx: &mut StageCtx, spec: &LlmSpec, rec: &Record) -> Result<String, String> {
    let first = !ctx.input_connected(StreamId::PRIMARY);
    let (text, had_placeholder) = interpolate_template(ctx, &spec.prompt, rec)?;
    if first || had_placeholder {
        return Ok(text);
    }
    let record = rec.to_string_lossy();
    if record.is_empty() {
        return Ok(text);
    }
    if text.is_empty() {
        return Ok(record);
    }
    if text.ends_with('\n') {
        Ok(format!("{text}{record}"))
    } else {
        Ok(format!("{text}\n{record}"))
    }
}

fn interpolate_template(
    ctx: &mut StageCtx,
    template: &str,
    rec: &Record,
) -> Result<(String, bool), String> {
    let mut out = String::new();
    let mut rest = template;
    let mut had = false;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(name) = placeholder_name(after) {
            let value = if name == "record" {
                rec.to_string_lossy()
            } else {
                let path = parse_json_field_ref(name).expect("placeholder_name checked $path");
                field_display(ctx, rec, &path, name)?
            };
            out.push_str(&value);
            rest = &after[name.len() + 1..];
            had = true;
        } else {
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    Ok((out, had))
}

/// Text after `{`. A placeholder is `{record}` or `{$field}` (including nested
/// paths). Any other `{` is copied as written, so a JSON example in the prompt
/// stays as JSON.
fn placeholder_name(after_open: &str) -> Option<&str> {
    let end = after_open.find('}')?;
    let name = &after_open[..end];
    if name == "record" || parse_json_field_ref(name).is_some() {
        Some(name)
    } else {
        None
    }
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
                "LLM",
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

enum Emit {
    Continue,
    Stop,
    Limit,
}

fn emit_ok(ok: bool) -> Emit {
    if ok {
        Emit::Continue
    } else {
        Emit::Stop
    }
}

fn emit_result(
    ctx: &mut StageCtx,
    spec: &LlmSpec,
    first: bool,
    meta: Pending,
    result: Result<(HttpResponse, Redactor), HttpError>,
) -> Emit {
    match result {
        Ok((resp, redactor)) => {
            if (200..300).contains(&resp.status) {
                match chat_content(&resp.body) {
                    Ok(content) => {
                        emit_ok(write_success(ctx, spec, first, &meta, content, &redactor))
                    }
                    Err(e) => {
                        let msg = format!("LLM: {e}");
                        emit_ok(write_failure(
                            ctx,
                            &meta,
                            Some(resp.status),
                            &msg,
                            &redactor,
                        ))
                    }
                }
            } else {
                let msg = format!(
                    "LLM: {} {} returned {}",
                    spec.provider.as_str(),
                    redactor.redact(&meta.url),
                    resp.status
                );
                let msg = annotate_http_error(msg, &resp);
                emit_ok(write_failure(
                    ctx,
                    &meta,
                    Some(resp.status),
                    &msg,
                    &redactor,
                ))
            }
        }
        Err(err) => {
            let redactor = Redactor::new();
            let msg = format!("LLM: {}", err.message);
            if err.message.contains("LIMIT") {
                Emit::Limit
            } else {
                emit_ok(write_failure(ctx, &meta, err.status, &msg, &redactor))
            }
        }
    }
}

fn annotate_http_error(mut msg: String, resp: &HttpResponse) -> String {
    if let Ok(v) = serde_json::from_slice::<Value>(&resp.body) {
        if let Some(err) = v.get("error") {
            let code = err
                .get("code")
                .and_then(|c| c.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if code.contains("content_filter") || code.contains("contentfilter") {
                return format!("{msg} (content filtering)");
            }
            if let Some(m) = err.get("message").and_then(|m| m.as_str()) {
                if !m.is_empty() {
                    msg = format!("{msg}: {m}");
                }
            }
        }
    }
    msg
}

fn chat_content(body: &[u8]) -> Result<String, String> {
    let text = std::str::from_utf8(body).map_err(|_| "response is not valid JSON")?;
    let v: Value = serde_json::from_str(text.trim()).map_err(|_| "response is not valid JSON")?;
    if let Some(err) = v.get("error") {
        let code = err
            .get("code")
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if code.contains("content_filter") || code.contains("contentfilter") {
            return Err("the model response was blocked by content filtering".into());
        }
        if let Some(m) = err.get("message").and_then(|m| m.as_str()) {
            if !m.is_empty() {
                return Err(m.to_string());
            }
        }
        return Err("the model returned an error".into());
    }
    let choices = v
        .get("choices")
        .and_then(|c| c.as_array())
        .ok_or("response has no choices")?;
    let choice = choices.first().ok_or("response has no choices")?;
    let finish = choice
        .get("finish_reason")
        .and_then(|x| x.as_str())
        .unwrap_or("");
    if finish.eq_ignore_ascii_case("content_filter") {
        return Err("the model response was blocked by content filtering".into());
    }
    let message = choice.get("message").cloned().unwrap_or(Value::Null);
    if let Some(refusal) = message
        .get("refusal")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
    {
        return Err(format!("the model refused: {refusal}"));
    }
    let content = match message.get("content") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    };
    Ok(content)
}

fn write_success(
    ctx: &mut StageCtx,
    spec: &LlmSpec,
    first: bool,
    meta: &Pending,
    content: String,
    redactor: &Redactor,
) -> bool {
    if !ctx.output_connected(StreamId::PRIMARY) {
        if ctx.input_connected(StreamId::PRIMARY) {
            ctx.short_input();
        }
        return false;
    }
    ctx.select_output(StreamId::PRIMARY);
    let records = match success_records(spec, first, meta, &content) {
        Ok(r) => r,
        Err(e) => {
            return write_failure(ctx, meta, None, &format!("LLM: {e}"), redactor);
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
    spec: &LlmSpec,
    first: bool,
    meta: &Pending,
    content: &str,
) -> Result<Vec<Record>, String> {
    if spec.json {
        let parsed = parse_json_reply(content)?;
        if let Some((path, _)) = &spec.into {
            let mut obj = parse_json_object(meta.input.as_bytes())
                .map_err(|_| "INTO needs a JSON object input".to_string())?;
            set_json_path(&mut obj, path, parsed, true)?;
            return Ok(vec![record_from_json_object(obj)?]);
        }
        if first {
            return json_first_records(parsed);
        }
        merge_json_reply(meta, parsed)
    } else if let Some((path, _)) = &spec.into {
        let mut obj = parse_json_object(meta.input.as_bytes())
            .map_err(|_| "INTO needs a JSON object input".to_string())?;
        set_json_path(&mut obj, path, Value::String(content.to_string()), true)?;
        Ok(vec![record_from_json_object(obj)?])
    } else if first {
        Ok(content.lines().map(Record::from).collect())
    } else {
        Ok(vec![Record::from(content)])
    }
}

fn json_first_records(parsed: Value) -> Result<Vec<Record>, String> {
    objects_from_first_json(parsed)?
        .into_iter()
        .map(record_from_json_object)
        .collect()
}

fn objects_from_first_json(parsed: Value) -> Result<Vec<Value>, String> {
    let items = match parsed {
        Value::Array(items) => items,
        Value::Object(map) => unwrap_object_records(map),
        _ => {
            return Err("json reply is not a JSON object or an array of objects".into());
        }
    };
    if items.iter().any(|item| !item.is_object()) {
        return Err("json reply array must contain objects".into());
    }
    Ok(items)
}

/// OpenAI JSON mode returns a top-level object. Prefer `{"records":[...]}`.
/// A single other key whose value is an array of objects is unwrapped too,
/// so a model that names the array `customers` still yields one record each.
/// Any other object is one record.
fn unwrap_object_records(map: Map<String, Value>) -> Vec<Value> {
    if let Some(Value::Array(items)) = map.get("records") {
        return items.clone();
    }
    if map.len() == 1 {
        if let Some(Value::Array(items)) = map.values().next() {
            if items.is_empty() || items.iter().all(|i| i.is_object()) {
                return items.clone();
            }
        }
    }
    vec![Value::Object(map)]
}

fn merge_json_reply(meta: &Pending, parsed: Value) -> Result<Vec<Record>, String> {
    let extra = parsed
        .as_object()
        .ok_or("json merge expects a JSON object, not an array")?;
    let mut obj = parse_json_object(meta.input.as_bytes()).map_err(|_| {
        "json merge needs a JSON object input; use INTO $field to keep the original record, or omit JSON to replace it with the reply"
            .to_string()
    })?;
    let map = obj
        .as_object_mut()
        .ok_or("json merge needs a JSON object input")?;
    for (k, v) in extra {
        map.insert(k.clone(), v.clone());
    }
    Ok(vec![record_from_json_object(obj)?])
}

fn parse_json_reply(content: &str) -> Result<Value, String> {
    let text = strip_json_fence(content);
    serde_json::from_str(text).map_err(|_| "reply is not valid JSON".to_string())
}

fn strip_json_fence(s: &str) -> &str {
    let t = s.trim();
    let t = if let Some(rest) = t.strip_prefix("```json") {
        rest
    } else if let Some(rest) = t.strip_prefix("```JSON") {
        rest
    } else if let Some(rest) = t.strip_prefix("```") {
        rest
    } else {
        t
    };
    t.strip_suffix("```").unwrap_or(t).trim()
}

fn write_failure(
    ctx: &mut StageCtx,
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
    let json = serde_json::to_string(&Value::Object(map))
        .unwrap_or_else(|_| format!(r#"{{"error":"{}"}}"#, message.replace('"', "'")));
    Record::from(redactor.redact(&json))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parse_ollama_tag() {
        let s = parse_llm(&args(&["ollama:llama3.2:latest", "/hello/"])).unwrap();
        assert_eq!(s.provider, Provider::Ollama);
        assert_eq!(s.model, "llama3.2:latest");
        assert_eq!(s.prompt, "hello");
        assert_eq!(s.limit, 1000);
        assert_eq!(s.parallel, 1);
    }

    #[test]
    fn parse_openrouter_slash_and_variant() {
        let s = parse_llm(&args(&["openrouter:anthropic/claude-sonnet-4", "/hello/"])).unwrap();
        assert_eq!(s.provider, Provider::OpenRouter);
        assert_eq!(s.model, "anthropic/claude-sonnet-4");
        let free = parse_llm(&args(&[
            "openrouter:meta-llama/llama-3.3-70b-instruct:free",
            "/hello/",
        ]))
        .unwrap();
        assert_eq!(free.provider, Provider::OpenRouter);
        assert_eq!(free.model, "meta-llama/llama-3.3-70b-instruct:free");
    }

    #[test]
    fn parse_into_json_system() {
        let s = parse_llm(&args(&[
            "azure:my-deployment",
            "/Rate {$review_text}/",
            "json",
            "into",
            "$sentiment",
            "system",
            "/Be brief/",
        ]))
        .unwrap();
        assert_eq!(s.provider, Provider::Azure);
        assert!(s.json);
        assert_eq!(s.into.as_ref().unwrap().1, "$sentiment");
        assert_eq!(s.system.as_deref(), Some("Be brief"));
    }

    #[test]
    fn literal_key_rejected() {
        let err =
            parse_llm(&args(&["openai:gpt-4o-mini", "/hi/", "key", "sk-secret"])).unwrap_err();
        assert!(err.contains("ENV"), "{err}");
        assert!(!err.contains("sk-secret"), "{err}");
    }

    #[test]
    fn unknown_provider() {
        let err = parse_llm(&args(&["acme:model", "/hi/"])).unwrap_err();
        assert!(err.contains("unknown provider"), "{err}");
        assert!(err.contains("openrouter"), "{err}");
    }

    #[test]
    fn openrouter_default_url() {
        let spec = parse_llm(&args(&["openrouter:anthropic/claude-sonnet-4", "/hi/"])).unwrap();
        assert_eq!(
            completions_url(&spec).unwrap(),
            "https://openrouter.ai/api/v1/chat/completions"
        );
    }

    #[test]
    fn join_chat_url() {
        assert_eq!(
            join_chat_completions("http://127.0.0.1:9/v1"),
            "http://127.0.0.1:9/v1/chat/completions"
        );
        assert_eq!(
            join_chat_completions("http://127.0.0.1:9/v1/chat/completions"),
            "http://127.0.0.1:9/v1/chat/completions"
        );
        assert_eq!(
            azure_v1_root("https://res.openai.azure.com"),
            "https://res.openai.azure.com/openai/v1"
        );
        assert_eq!(
            azure_v1_root("https://res.openai.azure.com/openai/v1"),
            "https://res.openai.azure.com/openai/v1"
        );
    }

    #[test]
    fn strip_fence() {
        assert_eq!(strip_json_fence("```json\n{\"a\":1}\n```"), "{\"a\":1}");
    }

    #[test]
    fn placeholder_only_record_and_dollar_fields() {
        assert_eq!(placeholder_name("record} rest"), Some("record"));
        assert_eq!(placeholder_name("$review_text} x"), Some("$review_text"));
        assert_eq!(placeholder_name("$address.city}"), Some("$address.city"));
        assert_eq!(placeholder_name(r#""customer":"Ann"}"#), None);
        assert_eq!(placeholder_name("record extra}"), None);
        assert_eq!(placeholder_name(""), None);
    }

    #[test]
    fn first_json_unwraps_records_wrapper() {
        let v = json!({"records":[{"customer":"Ann"},{"customer":"Ben"}]});
        let items = objects_from_first_json(v).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["customer"], "Ann");
    }

    #[test]
    fn first_json_unwraps_single_key_array() {
        let v = json!({"customers":[{"city":"Boston"},{"city":"Denver"}]});
        let items = objects_from_first_json(v).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[1]["city"], "Denver");
    }

    #[test]
    fn first_json_keeps_a_data_object() {
        let v = json!({"customer":"Ann","city":"Boston"});
        let items = objects_from_first_json(v).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["city"], "Boston");
    }

    #[test]
    fn first_json_accepts_a_bare_array() {
        let v = json!([{"customer":"Ann"}]);
        let items = objects_from_first_json(v).unwrap();
        assert_eq!(items.len(), 1);
    }

    #[test]
    fn endpoint_does_not_send_default_provider_key() {
        let openai = parse_llm(&args(&[
            "openai:gpt-4o-mini",
            "/hi/",
            "endpoint",
            "http://127.0.0.1:9/v1",
        ]))
        .unwrap();
        assert!(auth_headers(&openai).is_empty());
        let azure = parse_llm(&args(&[
            "azure:dep",
            "/hi/",
            "endpoint",
            "http://127.0.0.1:9/v1",
        ]))
        .unwrap();
        assert!(auth_headers(&azure).is_empty());
        let with_key = parse_llm(&args(&[
            "openai:gpt-4o-mini",
            "/hi/",
            "key",
            "env",
            "LOCAL_LLM_KEY",
            "endpoint",
            "http://127.0.0.1:9/v1",
        ]))
        .unwrap();
        assert_eq!(auth_headers(&with_key).len(), 1);
        let openai_default = parse_llm(&args(&["openai:gpt-4o-mini", "/hi/"])).unwrap();
        assert_eq!(auth_headers(&openai_default).len(), 1);
        let openrouter = parse_llm(&args(&[
            "openrouter:anthropic/claude-sonnet-4",
            "/hi/",
            "endpoint",
            "http://127.0.0.1:9/v1",
        ]))
        .unwrap();
        assert!(auth_headers(&openrouter).is_empty());
        let openrouter_default =
            parse_llm(&args(&["openrouter:anthropic/claude-sonnet-4", "/hi/"])).unwrap();
        assert_eq!(auth_headers(&openrouter_default).len(), 1);
    }

    #[test]
    fn first_json_system_asks_for_records() {
        let spec = parse_llm(&args(&["ollama:llama3.2", "/List/", "json"])).unwrap();
        let sys = combined_system(&spec, true).unwrap();
        assert!(sys.contains("records"), "{sys}");
        let mid = combined_system(&spec, false).unwrap();
        assert!(!mid.contains("records"), "{mid}");
        assert!(mid.contains("JSON object"), "{mid}");
    }
}
