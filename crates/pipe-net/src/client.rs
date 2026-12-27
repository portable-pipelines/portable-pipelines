//! ureq 3 blocking client with rustls (ring) and the OS trust store.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ureq::tls::{RootCerts, TlsConfig};
use ureq::Agent;

use crate::secret::{Redactor, Secret};

/// A cap on HTTP round-trips, including retries. Shared across worker threads.
#[derive(Clone, Debug)]
pub struct CallBudget {
    used: Arc<AtomicU64>,
    max: u64,
}

impl CallBudget {
    pub fn new(max: u64) -> Self {
        Self {
            used: Arc::new(AtomicU64::new(0)),
            max,
        }
    }

    pub fn max(&self) -> u64 {
        self.max
    }

    pub fn used(&self) -> u64 {
        self.used.load(Ordering::SeqCst)
    }

    /// Reserve one call. `Err(max)` when the cap is already reached.
    pub fn try_consume(&self) -> Result<(), u64> {
        loop {
            let n = self.used.load(Ordering::SeqCst);
            if n >= self.max {
                return Err(self.max);
            }
            if self
                .used
                .compare_exchange(n, n + 1, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                return Ok(());
            }
        }
    }
}

/// HTTP methods the `http` stage accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
            Self::Head => "HEAD",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        match word.to_ascii_uppercase().as_str() {
            "GET" => Some(Self::Get),
            "POST" => Some(Self::Post),
            "PUT" => Some(Self::Put),
            "PATCH" => Some(Self::Patch),
            "DELETE" => Some(Self::Delete),
            "HEAD" => Some(Self::Head),
            _ => None,
        }
    }

    /// POST, PUT, and PATCH send a body unless the caller says otherwise.
    pub fn default_sends_body(self) -> bool {
        matches!(self, Self::Post | Self::Put | Self::Patch)
    }
}

/// A request header: a literal or a value read from the environment at send time.
#[derive(Clone, Debug)]
pub enum HeaderValue {
    Literal(String),
    Env(Secret),
    /// `Authorization: Bearer <value>`. If the value already starts with
    /// `Bearer `, it is sent as-is. The raw key is redacted.
    BearerEnv(Secret),
}

#[derive(Clone, Debug)]
pub struct Header {
    pub name: String,
    pub value: HeaderValue,
}

#[derive(Clone, Debug)]
pub struct HttpRequest {
    pub method: Method,
    pub url: String,
    pub headers: Vec<Header>,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct HttpResponse {
    pub url: String,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub elapsed: Duration,
}

#[derive(Clone, Debug)]
pub struct HttpError {
    pub url: String,
    pub status: Option<u16>,
    pub message: String,
    pub timeout: bool,
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for HttpError {}

/// True when a header must not take a literal value (use `ENV` instead).
pub fn header_is_sensitive(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == "authorization"
        || n == "cookie"
        || n == "proxy-authorization"
        || n.contains("key")
        || n.contains("token")
        || n.contains("secret")
}

fn envelope_hides_header(name: &str) -> bool {
    header_is_sensitive(name)
}

/// Blocking HTTP client. `Agent` is cheap to clone (shared pool).
#[derive(Clone)]
pub struct Client {
    agent: Agent,
}

const MAX_REDIRECTS: u32 = 10;

impl Client {
    pub fn new(timeout: Duration) -> Self {
        Self {
            agent: build_agent(timeout),
        }
    }

    pub fn send(&self, req: &HttpRequest) -> Result<(HttpResponse, Redactor), HttpError> {
        let mut redactor = Redactor::new();
        let mut headers = resolve_headers(req, &mut redactor)?;
        let started = Instant::now();
        let mut url = req.url.clone();
        let mut method = req.method;
        let mut body = req.body.clone();

        for hop in 0..=MAX_REDIRECTS {
            let pairs: Vec<(String, String)> = headers
                .iter()
                .map(|h| (h.name.clone(), h.value.clone()))
                .collect();
            let result = dispatch(&self.agent, method, &url, &pairs, &body);
            let elapsed = started.elapsed();
            match result {
                Ok(mut resp) => {
                    let status = resp.status().as_u16();
                    let resp_headers = collect_headers(resp.headers(), &redactor);
                    if hop < MAX_REDIRECTS {
                        if let Some((next_method, keep_body, location)) =
                            follow_redirect(status, method, &resp_headers)
                        {
                            let next_url = match resolve_location(&url, &location) {
                                Some(u) => u,
                                None => {
                                    let body = read_body(&mut resp)
                                        .map_err(|e| ureq_error(&req.url, e, elapsed))?;
                                    return Ok((
                                        HttpResponse {
                                            url: req.url.clone(),
                                            status,
                                            headers: resp_headers,
                                            body,
                                            elapsed,
                                        },
                                        redactor,
                                    ));
                                }
                            };
                            drop(resp);
                            if !same_origin(&url, &next_url) {
                                headers.retain(|h| !h.credential);
                            }
                            headers.retain(|h| !is_redirect_hop_header(&h.name));
                            if !keep_body {
                                body = Vec::new();
                                headers.retain(|h| !h.name.eq_ignore_ascii_case("content-type"));
                            }
                            method = next_method;
                            url = next_url;
                            continue;
                        }
                    } else if is_redirect_status(status) {
                        return Err(HttpError {
                            url: req.url.clone(),
                            status: Some(status),
                            message: format!("too many redirects for {}", req.url),
                            timeout: false,
                        });
                    }
                    let body =
                        read_body(&mut resp).map_err(|e| ureq_error(&req.url, e, elapsed))?;
                    return Ok((
                        HttpResponse {
                            url: req.url.clone(),
                            status,
                            headers: resp_headers,
                            body,
                            elapsed,
                        },
                        redactor,
                    ));
                }
                Err(e) => return Err(ureq_error(&req.url, e, elapsed)),
            }
        }
        Err(HttpError {
            url: req.url.clone(),
            status: None,
            message: format!("too many redirects for {}", req.url),
            timeout: false,
        })
    }
}

fn build_agent(timeout: Duration) -> Agent {
    let tls = TlsConfig::builder().root_certs(root_certs()).build();
    let mut builder = Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .timeout_per_call(Some(timeout))
        // Follow redirects in Client::send so credential headers can be
        // dropped on a cross-origin hop. ureq would keep custom ones.
        .max_redirects(0)
        .tls_config(tls)
        .user_agent(format!("pipe/{}", env!("CARGO_PKG_VERSION")))
        // One response per TCP connection (the mock and many servers send
        // Connection: close). An idle pooled socket is already shut; reuse
        // of it was RST on Windows and left 429 retries on macOS.
        .max_idle_connections(0)
        .max_idle_connections_per_host(0);
    if let Some(proxy) = ureq::Proxy::try_from_env() {
        builder = builder.proxy(Some(proxy));
    }
    builder.build().new_agent()
}

/// OS trust store on the usual desktop and server targets; Mozilla list elsewhere.
fn root_certs() -> RootCerts {
    #[cfg(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "ios",
        target_os = "linux",
        target_os = "android",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd"
    ))]
    {
        RootCerts::PlatformVerifier
    }
    #[cfg(not(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "ios",
        target_os = "linux",
        target_os = "android",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd"
    )))]
    {
        RootCerts::WebPki
    }
}

struct ResolvedHeader {
    name: String,
    value: String,
    credential: bool,
}

fn resolve_headers(
    req: &HttpRequest,
    redactor: &mut Redactor,
) -> Result<Vec<ResolvedHeader>, HttpError> {
    let mut out = Vec::with_capacity(req.headers.len());
    for h in &req.headers {
        let (value, from_secret) = match &h.value {
            HeaderValue::Literal(v) => (v.clone(), false),
            HeaderValue::Env(secret) => match secret.get() {
                Ok(v) => {
                    redactor.add(&v);
                    (v, true)
                }
                Err(msg) => {
                    return Err(HttpError {
                        url: req.url.clone(),
                        status: None,
                        message: msg,
                        timeout: false,
                    });
                }
            },
            HeaderValue::BearerEnv(secret) => match secret.get() {
                Ok(v) => {
                    redactor.add(&v);
                    if v.len() >= 7 && v[..7].eq_ignore_ascii_case("bearer ") {
                        (v, true)
                    } else {
                        let prefixed = format!("Bearer {v}");
                        redactor.add(&prefixed);
                        (prefixed, true)
                    }
                }
                Err(msg) => {
                    return Err(HttpError {
                        url: req.url.clone(),
                        status: None,
                        message: msg,
                        timeout: false,
                    });
                }
            },
        };
        let credential = from_secret || header_is_sensitive(&h.name);
        out.push(ResolvedHeader {
            name: h.name.clone(),
            value,
            credential,
        });
    }
    Ok(out)
}

fn is_redirect_status(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

/// If this 3xx should be followed, the next method, whether the body is kept,
/// and the Location value. Matches ureq: 307/308 with a body method or DELETE
/// is not followed; 301/302/303 become GET (HEAD stays HEAD).
fn follow_redirect(
    status: u16,
    method: Method,
    headers: &[(String, String)],
) -> Option<(Method, bool, String)> {
    if !is_redirect_status(status) {
        return None;
    }
    let location = headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("location"))
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty())?;
    if status == 307 || status == 308 {
        if method.default_sends_body() || matches!(method, Method::Delete) {
            return None;
        }
        return Some((method, true, location));
    }
    if matches!(method, Method::Head) {
        Some((Method::Head, false, location))
    } else {
        Some((Method::Get, false, location))
    }
}

fn is_redirect_hop_header(name: &str) -> bool {
    name.eq_ignore_ascii_case("host")
        || name.eq_ignore_ascii_case("content-length")
        || name.eq_ignore_ascii_case("transfer-encoding")
        || name.eq_ignore_ascii_case("connection")
}

/// Scheme, host (lowercase), and effective port. `None` when the URL is not
/// `http` or `https`.
fn origin_parts(url: &str) -> Option<(String, String, u16)> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return None;
    }
    let hostport = match authority.rsplit_once('@') {
        Some((_, h)) => h,
        None => authority,
    };
    let (host, port) = if let Some(rest) = hostport.strip_prefix('[') {
        let end = rest.find(']')?;
        let host = rest[..end].to_ascii_lowercase();
        let after = &rest[end + 1..];
        let port = if let Some(p) = after.strip_prefix(':') {
            p.parse().ok()?
        } else {
            default_port(&scheme)
        };
        (host, port)
    } else if let Some((h, p)) = hostport.rsplit_once(':') {
        if p.bytes().all(|b| b.is_ascii_digit()) {
            (h.to_ascii_lowercase(), p.parse().ok()?)
        } else {
            (hostport.to_ascii_lowercase(), default_port(&scheme))
        }
    } else {
        (hostport.to_ascii_lowercase(), default_port(&scheme))
    };
    if host.is_empty() {
        return None;
    }
    Some((scheme, host, port))
}

fn default_port(scheme: &str) -> u16 {
    if scheme == "https" {
        443
    } else {
        80
    }
}

fn same_origin(a: &str, b: &str) -> bool {
    match (origin_parts(a), origin_parts(b)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

fn resolve_location(base: &str, location: &str) -> Option<String> {
    let loc = location.trim();
    if loc.is_empty() {
        return None;
    }
    let loc = loc.split('#').next().unwrap_or(loc);
    if let Some((scheme, _)) = loc.split_once("://") {
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "http" && scheme != "https" {
            return None;
        }
        return Some(loc.to_string());
    }
    let (base_scheme, rest) = base.split_once("://")?;
    let base_scheme = base_scheme.to_ascii_lowercase();
    if base_scheme != "http" && base_scheme != "https" {
        return None;
    }
    if let Some(stripped) = loc.strip_prefix("//") {
        return Some(format!("{base_scheme}://{stripped}"));
    }
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let prefix = format!("{base_scheme}://{}", &rest[..auth_end]);
    if loc.starts_with('/') {
        return Some(format!("{prefix}{loc}"));
    }
    let path_and_more = if auth_end < rest.len() && rest.as_bytes()[auth_end] == b'/' {
        &rest[auth_end..]
    } else {
        "/"
    };
    let path = path_and_more
        .split(['?', '#'])
        .next()
        .unwrap_or(path_and_more);
    let dir = match path.rfind('/') {
        Some(i) => &path[..=i],
        None => "/",
    };
    Some(format!("{prefix}{dir}{loc}"))
}

fn collect_headers(headers: &ureq::http::HeaderMap, redactor: &Redactor) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (name, value) in headers.iter() {
        let name_s = name.as_str().to_string();
        let raw = value.to_str().unwrap_or("").to_string();
        let shown = if envelope_hides_header(&name_s) || redactor.hides(&raw) {
            "***".to_string()
        } else {
            redactor.redact(&raw)
        };
        out.push((name_s, shown));
    }
    out
}

fn read_body(resp: &mut ureq::http::Response<ureq::Body>) -> Result<Vec<u8>, ureq::Error> {
    const LIMIT: u64 = 32 * 1024 * 1024;
    resp.body_mut().with_config().limit(LIMIT).read_to_vec()
}

fn dispatch(
    agent: &Agent,
    method: Method,
    url: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    match method {
        Method::Get => {
            let mut b = agent.get(url);
            for (k, v) in headers {
                b = b.header(k, v);
            }
            if body.is_empty() {
                b.call()
            } else {
                run_with_body(agent, "GET", url, headers, body)
            }
        }
        Method::Head => {
            let mut b = agent.head(url);
            for (k, v) in headers {
                b = b.header(k, v);
            }
            b.call()
        }
        Method::Delete => {
            let mut b = agent.delete(url);
            for (k, v) in headers {
                b = b.header(k, v);
            }
            if body.is_empty() {
                b.call()
            } else {
                run_with_body(agent, "DELETE", url, headers, body)
            }
        }
        Method::Post => send_body(agent.post(url), headers, body),
        Method::Put => send_body(agent.put(url), headers, body),
        Method::Patch => send_body(agent.patch(url), headers, body),
    }
}

fn send_body(
    mut b: ureq::RequestBuilder<ureq::typestate::WithBody>,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    for (k, v) in headers {
        b = b.header(k, v);
    }
    b.send(body)
}

fn run_with_body(
    agent: &Agent,
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    let mut builder = ureq::http::Request::builder().method(method).uri(url);
    for (k, v) in headers {
        builder = builder.header(k.as_str(), v.as_str());
    }
    let request = builder
        .body(body.to_vec())
        .map_err(|e| ureq::Error::BadUri(e.to_string()))?;
    agent.run(request)
}

fn ureq_error(url: &str, err: ureq::Error, _elapsed: Duration) -> HttpError {
    let message = err.to_string();
    let timeout = is_timeout(&err, &message);
    HttpError {
        url: url.to_string(),
        status: None,
        message: if timeout {
            format!("timed out talking to {url}")
        } else {
            format!("connection error for {url}: {message}")
        },
        timeout,
    }
}

fn is_timeout(err: &ureq::Error, message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    m.contains("timed out") || m.contains("timeout") || matches!(err, ureq::Error::Timeout(_))
}

fn should_retry_status(status: u16) -> bool {
    status == 429 || (500..600).contains(&status)
}

fn retry_delay(resp: Option<&HttpResponse>, attempt: u32) -> Duration {
    if let Some(resp) = resp {
        if resp.status == 429 {
            if let Some((_, v)) = resp
                .headers
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case("retry-after"))
            {
                if let Ok(secs) = v.trim().parse::<u64>() {
                    return Duration::from_secs(secs.min(60));
                }
            }
        }
    }
    let ms = 200u64.saturating_mul(1u64 << attempt.min(5));
    Duration::from_millis(ms.min(5_000))
}

/// Send `req`, retrying connection errors, 429, and 5xx up to `retry` times.
///
/// `cancel` is checked between attempts. Sleeps happen on this thread.
pub fn send_with_retry(
    client: &Client,
    req: &HttpRequest,
    retry: u32,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<(HttpResponse, Redactor), HttpError> {
    send_with_retry_budget(client, req, retry, cancel, None)
}

/// Like [`send_with_retry`], and each retry (not the first attempt) consumes
/// one unit of `budget` when it is present.
pub fn send_with_retry_budget(
    client: &Client,
    req: &HttpRequest,
    retry: u32,
    cancel: &std::sync::atomic::AtomicBool,
    budget: Option<&CallBudget>,
) -> Result<(HttpResponse, Redactor), HttpError> {
    use std::sync::atomic::Ordering;
    let mut last_transport: Option<HttpError> = None;
    for attempt in 0..=retry {
        if cancel.load(Ordering::SeqCst) {
            return Err(HttpError {
                url: req.url.clone(),
                status: None,
                message: "request canceled".into(),
                timeout: false,
            });
        }
        if attempt > 0 {
            if let Some(budget) = budget {
                if budget.try_consume().is_err() {
                    return Err(HttpError {
                        url: req.url.clone(),
                        status: None,
                        message: format!(
                            "LIMIT {} reached; another model call would be needed",
                            budget.max()
                        ),
                        timeout: false,
                    });
                }
            }
        }
        match client.send(req) {
            Ok((resp, redactor)) => {
                if should_retry_status(resp.status) && attempt < retry {
                    sleep_cancel(retry_delay(Some(&resp), attempt), cancel);
                    continue;
                }
                return Ok((resp, redactor));
            }
            Err(e) => {
                if attempt < retry && !cancel.load(Ordering::SeqCst) {
                    sleep_cancel(retry_delay(None, attempt), cancel);
                    last_transport = Some(e);
                    continue;
                }
                return Err(e);
            }
        }
    }
    Err(last_transport.unwrap_or_else(|| HttpError {
        url: req.url.clone(),
        status: None,
        message: format!("connection error for {}", req.url),
        timeout: false,
    }))
}

fn sleep_cancel(total: Duration, cancel: &std::sync::atomic::AtomicBool) {
    use std::sync::atomic::Ordering;
    let slice = Duration::from_millis(50);
    let mut left = total;
    while left > Duration::ZERO {
        if cancel.load(Ordering::SeqCst) {
            return;
        }
        let step = left.min(slice);
        std::thread::sleep(step);
        left = left.saturating_sub(step);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensitive_headers() {
        assert!(header_is_sensitive("Authorization"));
        assert!(header_is_sensitive("Cookie"));
        assert!(header_is_sensitive("Proxy-Authorization"));
        assert!(header_is_sensitive("X-Api-Key"));
        assert!(header_is_sensitive("X-Auth-Token"));
        assert!(header_is_sensitive("client-secret"));
        assert!(!header_is_sensitive("Content-Type"));
        assert!(!header_is_sensitive("Accept"));
    }

    #[test]
    fn method_parse() {
        assert_eq!(Method::parse("get"), Some(Method::Get));
        assert_eq!(Method::parse("PATCH"), Some(Method::Patch));
        assert!(Method::parse("OPTIONS").is_none());
    }

    fn client() -> Client {
        Client::new(Duration::from_secs(2))
    }

    fn get(url: &str) -> HttpRequest {
        HttpRequest {
            method: Method::Get,
            url: url.to_string(),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    #[test]
    fn get_json_object() {
        use crate::mock::{MockResponse, MockServer};
        let server = MockServer::spawn(|req, _| match req.path.as_str() {
            "/json" => MockResponse::json(200, r#"{"city":"Boston"}"#),
            _ => MockResponse::status(404),
        });
        let (resp, _) = client().send(&get(&server.url("/json"))).unwrap();
        assert_eq!(resp.status, 200);
        assert_eq!(
            std::str::from_utf8(&resp.body).unwrap(),
            r#"{"city":"Boston"}"#
        );
    }

    #[test]
    fn retry_503_then_200() {
        use crate::mock::{MockResponse, MockServer};
        let server = MockServer::spawn(|req, n| match (req.path.as_str(), n) {
            ("/retry", 1) => MockResponse::status(503),
            ("/retry", _) => MockResponse::text(200, "ok"),
            _ => MockResponse::status(404),
        });
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let (resp, _) =
            send_with_retry(&client(), &get(&server.url("/retry")), 2, &cancel).unwrap();
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, b"ok");
    }

    #[test]
    fn retry_after_zero() {
        use crate::mock::{MockResponse, MockServer};
        let server = MockServer::spawn(|req, n| match (req.path.as_str(), n) {
            ("/wait", 1) => MockResponse::status(429).header("Retry-After", "0"),
            ("/wait", _) => MockResponse::text(200, "done"),
            _ => MockResponse::status(404),
        });
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let (resp, _) = send_with_retry(&client(), &get(&server.url("/wait")), 1, &cancel).unwrap();
        assert_eq!(resp.status, 200);
    }

    #[test]
    fn chunked_body() {
        use crate::mock::{MockResponse, MockServer};
        let mut last = None;
        for _ in 0..3 {
            let server = MockServer::spawn(|req, _| match req.path.as_str() {
                "/chunk" => MockResponse::chunked(200, b"hello world".to_vec()),
                _ => MockResponse::status(404),
            });
            let client = client();
            match client.send(&get(&server.url("/chunk"))) {
                Ok((resp, _)) => {
                    assert_eq!(resp.status, 200);
                    assert_eq!(resp.body, b"hello world");
                    return;
                }
                Err(e) => last = Some(e),
            }
        }
        panic!("{}", last.unwrap());
    }

    #[test]
    fn redirect_to_json() {
        use crate::mock::{MockResponse, MockServer};
        let mut last = None;
        for _ in 0..8 {
            let server = MockServer::spawn(|req, _| match req.path.as_str() {
                "/go" => MockResponse::redirect("/json"),
                "/json" => MockResponse::json(200, r#"{"ok":true}"#),
                _ => MockResponse::status(404),
            });
            match client().send(&get(&server.url("/go"))) {
                Ok((resp, _)) => {
                    assert_eq!(resp.status, 200);
                    assert!(std::str::from_utf8(&resp.body).unwrap().contains("ok"));
                    return;
                }
                Err(e) => last = Some(e),
            }
        }
        panic!("{}", last.unwrap());
    }

    #[test]
    fn post_echo_headers_and_body() {
        use crate::mock::{MockResponse, MockServer};
        std::env::set_var("PIPE_NET_BEARER", "s3cret-token");
        let mut last = None;
        for _ in 0..8 {
            let server = MockServer::spawn(|req, _| {
                if req.path == "/echo" {
                    let auth = req
                        .headers
                        .iter()
                        .find(|(n, _)| n.eq_ignore_ascii_case("authorization"))
                        .map(|(_, v)| v.as_str())
                        .unwrap_or("");
                    MockResponse::json(
                        200,
                        format!(
                            r#"{{"auth":"{}","body":"{}"}}"#,
                            auth,
                            String::from_utf8_lossy(&req.body)
                        ),
                    )
                } else {
                    MockResponse::status(404)
                }
            });
            let req = HttpRequest {
                method: Method::Post,
                url: server.url("/echo"),
                headers: vec![Header {
                    name: "Authorization".into(),
                    value: HeaderValue::Env(Secret::from_env("PIPE_NET_BEARER")),
                }],
                body: b"hello".to_vec(),
            };
            match client().send(&req) {
                Ok((resp, redactor)) => {
                    assert_eq!(resp.status, 200);
                    assert!(redactor.hides("s3cret-token"));
                    let _ = resp;
                    std::env::remove_var("PIPE_NET_BEARER");
                    return;
                }
                Err(e) => last = Some(e),
            }
        }
        std::env::remove_var("PIPE_NET_BEARER");
        panic!("{}", last.unwrap());
    }

    #[test]
    fn sequential_chunked_then_redirect_on_one_server() {
        use crate::mock::{MockResponse, MockServer};
        let server = MockServer::spawn(|req, _| match req.path.as_str() {
            "/chunk" => MockResponse::chunked(200, b"hello world".to_vec()),
            "/go" => MockResponse::redirect("/json"),
            "/json" => MockResponse::json(200, r#"{"city":"Boston"}"#),
            "/missing" => MockResponse::text(404, "nope"),
            _ => MockResponse::status(404),
        });
        let client = client();
        let (chunk, _) = client.send(&get(&server.url("/chunk"))).unwrap();
        assert_eq!(chunk.body, b"hello world");
        let (bounced, _) = client.send(&get(&server.url("/go"))).unwrap();
        assert_eq!(bounced.status, 200);
        assert!(std::str::from_utf8(&bounced.body)
            .unwrap()
            .contains("Boston"));
        let missing = client.send(&get(&server.url("/missing"))).unwrap();
        assert_eq!(missing.0.status, 404);
        let (ok, _) = client.send(&get(&server.url("/json"))).unwrap();
        assert_eq!(ok.status, 200);
    }

    #[test]
    fn call_budget_caps_retries() {
        use crate::mock::{MockResponse, MockServer};
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let server = {
            let hits = std::sync::Arc::clone(&hits);
            MockServer::spawn(move |_, _| {
                hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                MockResponse::status(503)
            })
        };
        let budget = CallBudget::new(2);
        budget.try_consume().unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let err = send_with_retry_budget(
            &client(),
            &get(&server.url("/retry")),
            5,
            &cancel,
            Some(&budget),
        )
        .unwrap_err();
        assert!(
            err.message.contains("LIMIT") && err.message.contains("another model call"),
            "{}",
            err.message
        );
        // The first attempt plus the retry that hits the cap. Windows may RST
        // a second TCP connect while the mock still holds the 503 socket, so
        // the retry can fail before the handler runs; the budget still counts.
        assert_eq!(budget.used(), 2);
        assert!(
            hits.load(std::sync::atomic::Ordering::SeqCst) >= 1,
            "first attempt should reach the server"
        );
    }

    #[test]
    fn timeout_slow_reply() {
        use crate::mock::{MockResponse, MockServer};
        let server = MockServer::spawn(|req, _| match req.path.as_str() {
            "/slow" => MockResponse::text(200, "late").delayed(Duration::from_secs(3)),
            _ => MockResponse::status(404),
        });
        let client = Client::new(Duration::from_millis(200));
        let err = client.send(&get(&server.url("/slow"))).unwrap_err();
        assert!(
            err.timeout || err.message.contains("timed out") || err.message.contains("timeout"),
            "{}",
            err.message
        );
    }

    fn header_of<'a>(req: &'a crate::mock::CapturedRequest, name: &str) -> Option<&'a str> {
        req.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    #[test]
    fn same_origin_redirect_keeps_credential_headers() {
        use crate::mock::{MockResponse, MockServer};
        std::env::set_var("PIPE_NET_API_KEY", "dummy-azure-key");
        let mut last = None;
        for _ in 0..8 {
            let server = MockServer::spawn(|req, _| match req.path.as_str() {
                "/go" => MockResponse::redirect("/echo"),
                "/echo" => MockResponse::text(200, "ok"),
                _ => MockResponse::status(404),
            });
            let req = HttpRequest {
                method: Method::Get,
                url: server.url("/go"),
                headers: vec![
                    Header {
                        name: "api-key".into(),
                        value: HeaderValue::Env(Secret::from_env("PIPE_NET_API_KEY")),
                    },
                    Header {
                        name: "Authorization".into(),
                        value: HeaderValue::Literal("Bearer dummy-bearer".into()),
                    },
                    Header {
                        name: "Accept".into(),
                        value: HeaderValue::Literal("application/json".into()),
                    },
                ],
                body: Vec::new(),
            };
            match client().send(&req) {
                Ok((resp, _)) => {
                    assert_eq!(resp.status, 200);
                    let log = server.log();
                    let echo = log.iter().find(|r| r.path == "/echo").expect("followed");
                    assert_eq!(header_of(echo, "api-key"), Some("dummy-azure-key"));
                    assert_eq!(
                        header_of(echo, "authorization"),
                        Some("Bearer dummy-bearer")
                    );
                    assert_eq!(header_of(echo, "accept"), Some("application/json"));
                    std::env::remove_var("PIPE_NET_API_KEY");
                    return;
                }
                Err(e) => last = Some(e),
            }
        }
        std::env::remove_var("PIPE_NET_API_KEY");
        panic!("{}", last.unwrap());
    }

    #[test]
    fn cross_origin_redirect_drops_credential_headers() {
        use crate::mock::{MockResponse, MockServer};
        std::env::set_var("PIPE_NET_API_KEY", "dummy-azure-key");
        std::env::set_var("PIPE_NET_CUSTOM", "dummy-env-header");
        let mut last = None;
        for _ in 0..8 {
            let dest = MockServer::spawn(|req, _| match req.path.as_str() {
                "/echo" => MockResponse::text(200, "ok"),
                _ => MockResponse::status(404),
            });
            let dest_url = dest.url("/echo");
            let src = MockServer::spawn({
                let dest_url = dest_url.clone();
                move |req, _| match req.path.as_str() {
                    "/go" => MockResponse::redirect(&dest_url),
                    _ => MockResponse::status(404),
                }
            });
            let req = HttpRequest {
                method: Method::Get,
                url: src.url("/go"),
                headers: vec![
                    Header {
                        name: "api-key".into(),
                        value: HeaderValue::Env(Secret::from_env("PIPE_NET_API_KEY")),
                    },
                    Header {
                        name: "Authorization".into(),
                        value: HeaderValue::Literal("Bearer dummy-bearer".into()),
                    },
                    Header {
                        name: "Cookie".into(),
                        value: HeaderValue::Literal("session=dummy-cookie".into()),
                    },
                    Header {
                        name: "X-Trace".into(),
                        value: HeaderValue::Env(Secret::from_env("PIPE_NET_CUSTOM")),
                    },
                    Header {
                        name: "Accept".into(),
                        value: HeaderValue::Literal("application/json".into()),
                    },
                ],
                body: Vec::new(),
            };
            match client().send(&req) {
                Ok((resp, _)) => {
                    assert_eq!(resp.status, 200);
                    let first = src.log();
                    let go = first.iter().find(|r| r.path == "/go").expect("first hop");
                    assert_eq!(header_of(go, "api-key"), Some("dummy-azure-key"));
                    let echo = dest
                        .log()
                        .into_iter()
                        .find(|r| r.path == "/echo")
                        .expect("followed");
                    assert!(
                        header_of(&echo, "api-key").is_none(),
                        "api-key must not follow a cross-origin redirect: {:?}",
                        echo.headers
                    );
                    assert!(
                        header_of(&echo, "authorization").is_none(),
                        "Authorization must not follow a cross-origin redirect"
                    );
                    assert!(
                        header_of(&echo, "cookie").is_none(),
                        "Cookie must not follow a cross-origin redirect"
                    );
                    assert!(
                        header_of(&echo, "x-trace").is_none(),
                        "ENV-loaded headers must not follow a cross-origin redirect"
                    );
                    assert_eq!(header_of(&echo, "accept"), Some("application/json"));
                    std::env::remove_var("PIPE_NET_API_KEY");
                    std::env::remove_var("PIPE_NET_CUSTOM");
                    return;
                }
                Err(e) => last = Some(e),
            }
        }
        std::env::remove_var("PIPE_NET_API_KEY");
        std::env::remove_var("PIPE_NET_CUSTOM");
        panic!("{}", last.unwrap());
    }

    #[test]
    fn https_to_http_is_not_same_origin() {
        assert!(same_origin(
            "https://api.example.com/v1",
            "https://api.example.com/v2"
        ));
        assert!(!same_origin(
            "https://api.example.com/v1",
            "http://api.example.com/v1"
        ));
        assert!(!same_origin(
            "http://127.0.0.1:1/go",
            "http://127.0.0.1:2/echo"
        ));
        assert!(!same_origin(
            "https://good.example/a",
            "https://evil.example/a"
        ));
        assert_eq!(
            resolve_location("http://127.0.0.1:9/go", "/echo").as_deref(),
            Some("http://127.0.0.1:9/echo")
        );
        assert_eq!(
            resolve_location("http://127.0.0.1:9/dir/go", "echo").as_deref(),
            Some("http://127.0.0.1:9/dir/echo")
        );
    }
}
