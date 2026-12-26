//! In-process HTTP/1.1 server on 127.0.0.1 for tests. No TLS, no extra crates.

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// One request captured by the mock server.
#[derive(Clone, Debug)]
pub struct CapturedRequest {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Canned response. `handler` receives a 1-based hit count for this path.
#[derive(Clone, Debug)]
pub struct MockResponse {
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub delay: Duration,
    pub chunked: bool,
}

impl MockResponse {
    pub fn text(status: u16, body: impl Into<String>) -> Self {
        let body = body.into().into_bytes();
        Self {
            status,
            reason: reason_phrase(status).into(),
            headers: vec![("Content-Type".into(), "text/plain; charset=utf-8".into())],
            body,
            delay: Duration::ZERO,
            chunked: false,
        }
    }

    pub fn json(status: u16, body: impl Into<String>) -> Self {
        let body = body.into().into_bytes();
        Self {
            status,
            reason: reason_phrase(status).into(),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body,
            delay: Duration::ZERO,
            chunked: false,
        }
    }

    pub fn status(status: u16) -> Self {
        Self {
            status,
            reason: reason_phrase(status).into(),
            headers: Vec::new(),
            body: Vec::new(),
            delay: Duration::ZERO,
            chunked: false,
        }
    }

    pub fn redirect(location: impl Into<String>) -> Self {
        Self {
            status: 302,
            reason: "Found".into(),
            headers: vec![("Location".into(), location.into())],
            body: Vec::new(),
            delay: Duration::ZERO,
            chunked: false,
        }
    }

    pub fn chunked(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            reason: reason_phrase(status).into(),
            headers: Vec::new(),
            body: body.into(),
            delay: Duration::ZERO,
            chunked: true,
        }
    }

    pub fn delayed(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        302 => "Found",
        404 => "Not Found",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "OK",
    }
}

/// Loopback server. Dropping it stops the accept loop.
pub struct MockServer {
    addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    log: Arc<Mutex<Vec<CapturedRequest>>>,
    thread: Option<JoinHandle<()>>,
}

impl MockServer {
    pub fn spawn<F>(handler: F) -> Self
    where
        F: Fn(&CapturedRequest, u32) -> MockResponse + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock http server");
        listener
            .set_nonblocking(true)
            .expect("nonblocking mock listener");
        let addr = listener.local_addr().expect("local_addr");
        let shutdown = Arc::new(AtomicBool::new(false));
        let log = Arc::new(Mutex::new(Vec::new()));
        let hits = Arc::new(Mutex::new(std::collections::HashMap::<String, u32>::new()));
        let handler = Arc::new(handler);
        let thread = {
            let shutdown = Arc::clone(&shutdown);
            let log = Arc::clone(&log);
            thread::spawn(move || {
                while !shutdown.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            // BSD/macOS copies O_NONBLOCK from the listener onto
                            // the accepted socket. A WouldBlock on the first read
                            // was treated as EOF, so the mock dropped the TCP
                            // connection and ureq saw Peer disconnected / Broken pipe.
                            let _ = stream.set_nonblocking(false);
                            let shutdown = Arc::clone(&shutdown);
                            let log = Arc::clone(&log);
                            let hits = Arc::clone(&hits);
                            let handler = Arc::clone(&handler);
                            thread::spawn(move || {
                                if shutdown.load(Ordering::SeqCst) {
                                    return;
                                }
                                handle_conn(stream, handler.as_ref(), &log, &hits);
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => {
                            if shutdown.load(Ordering::SeqCst) {
                                break;
                            }
                            thread::sleep(Duration::from_millis(5));
                        }
                    }
                }
            })
        };
        Self {
            addr,
            shutdown,
            log,
            thread: Some(thread),
        }
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn url(&self, path: &str) -> String {
        let path = if path.starts_with('/') {
            path.to_string()
        } else {
            format!("/{path}")
        };
        format!("http://{}{}", self.addr, path)
    }

    pub fn log(&self) -> Vec<CapturedRequest> {
        self.log.lock().expect("mock log").clone()
    }

    pub fn stop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(100));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn handle_conn<F>(
    mut stream: TcpStream,
    handler: &F,
    log: &Mutex<Vec<CapturedRequest>>,
    hits: &Mutex<std::collections::HashMap<String, u32>>,
) where
    F: Fn(&CapturedRequest, u32) -> MockResponse,
{
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    // One request per connection: responses send Connection: close and the
    // ureq agent has idle pooling off. A keep-alive peek after the write
    // (especially a zero-budget peek that still used the 5s read timeout)
    // raced ureq's chunked decoder on macOS (Peer disconnected) and hung
    // Windows long enough for the 2s client timeout.
    let req = match read_request(&mut stream) {
        Some(r) => r,
        None => return,
    };
    let n = {
        let mut h = hits.lock().expect("hits");
        let e = h.entry(format!("{} {}", req.method, req.path)).or_insert(0);
        *e += 1;
        *e
    };
    {
        log.lock().expect("mock log").push(req.clone());
    }
    let resp = handler(&req, n);
    if !resp.delay.is_zero() {
        thread::sleep(resp.delay);
    }
    if write_response(&mut stream, &resp).is_err() {
        return;
    }
    // Do not shutdown(Write): that FIN raced ureq's chunked decoder.
    // Unix: wait for the client to close. Windows: a read-wait after
    // Connection: close aborts with 10053, so hold the socket without
    // reading, then drop.
    if cfg!(windows) {
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(1000));
            drop(stream);
        });
    } else {
        wait_peer_close(&mut stream);
    }
}

fn wait_peer_close(stream: &mut TcpStream) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buf = [0u8; 256];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
}

fn read_some(stream: &mut TcpStream, tmp: &mut [u8]) -> std::io::Result<usize> {
    loop {
        match stream.read(tmp) {
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(1));
                continue;
            }
            other => return other,
        }
    }
}

fn read_request(stream: &mut TcpStream) -> Option<CapturedRequest> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        let n = read_some(stream, &mut tmp).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.len() > 1024 * 1024 {
            return None;
        }
        if let Some(header_end) = find_header_end(&buf) {
            let header = std::str::from_utf8(&buf[..header_end]).ok()?;
            let mut lines = header.split("\r\n");
            let req_line = lines.next()?;
            let mut parts = req_line.split_whitespace();
            let method = parts.next()?.to_string();
            let path = parts.next()?.to_string();
            let mut headers = Vec::new();
            let mut content_length = 0usize;
            for line in lines {
                if line.is_empty() {
                    continue;
                }
                if let Some((n, v)) = line.split_once(':') {
                    let name = n.trim().to_string();
                    let value = v.trim().to_string();
                    if name.eq_ignore_ascii_case("content-length") {
                        content_length = value.parse().unwrap_or(0);
                    }
                    headers.push((name, value));
                }
            }
            let mut body = buf[header_end..].to_vec();
            while body.len() < content_length {
                let n = read_some(stream, &mut tmp).ok()?;
                if n == 0 {
                    break;
                }
                body.extend_from_slice(&tmp[..n]);
            }
            body.truncate(content_length);
            return Some(CapturedRequest {
                method,
                path,
                headers,
                body,
            });
        }
    }
    None
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4)
}

fn write_response(stream: &mut TcpStream, resp: &MockResponse) -> std::io::Result<()> {
    let mut out = Vec::new();
    out.extend_from_slice(format!("HTTP/1.1 {} {}\r\n", resp.status, resp.reason).as_bytes());
    out.extend_from_slice(b"Connection: close\r\n");
    for (k, v) in &resp.headers {
        out.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
    }
    if resp.chunked {
        out.extend_from_slice(b"Transfer-Encoding: chunked\r\n\r\n");
        let mut rest = resp.body.as_slice();
        while !rest.is_empty() {
            let n = rest.len().min(5);
            out.extend_from_slice(format!("{n:x}\r\n").as_bytes());
            out.extend_from_slice(&rest[..n]);
            out.extend_from_slice(b"\r\n");
            rest = &rest[n..];
        }
        out.extend_from_slice(b"0\r\n\r\n");
    } else {
        out.extend_from_slice(format!("Content-Length: {}\r\n\r\n", resp.body.len()).as_bytes());
        out.extend_from_slice(&resp.body);
    }
    stream.write_all(&out)?;
    stream.flush()
}
