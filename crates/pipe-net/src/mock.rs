//! In-process HTTP/1.1 server on 127.0.0.1 for tests. No TLS, no extra crates.

use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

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
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    enable_linger(&stream);
    // One response per TCP connection, matching Connection: close and the
    // client's max_idle_connections(0). After the body is written, shut the
    // write half so a chunked client sees a clean FIN instead of a RST
    // (Windows os error 10053, macOS os error 54).
    if let Some(req) = read_request(&mut stream) {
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
        let _ = write_response(&mut stream, &resp);
    }
    let _ = stream.set_nonblocking(false);
    // Unix: FIN after the body. Windows: leave the socket open until the
    // client closes — shutdown(Write) here was RST (os error 10053) on
    // chunked reads even with SO_LINGER.
    #[cfg(not(windows))]
    {
        let _ = stream.shutdown(Shutdown::Write);
    }
    drain_read(&mut stream);
    let _ = stream.set_nonblocking(false);
}

/// Winsock otherwise RST-closes a socket whose send buffer is not yet ACKed
/// (os error 10053 on chunked bodies). Linger waits for a graceful FIN.
fn enable_linger(stream: &TcpStream) {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawSocket;
        #[repr(C)]
        struct Linger {
            onoff: u16,
            linger: u16,
        }
        const SOL_SOCKET: i32 = 0xffff;
        const SO_LINGER: i32 = 0x0080;
        extern "system" {
            fn setsockopt(
                s: u64,
                level: i32,
                optname: i32,
                optval: *const core::ffi::c_void,
                optlen: i32,
            ) -> i32;
        }
        let linger = Linger {
            onoff: 1,
            linger: 2,
        };
        unsafe {
            let _ = setsockopt(
                stream.as_raw_socket(),
                SOL_SOCKET,
                SO_LINGER,
                (&linger as *const Linger).cast(),
                std::mem::size_of::<Linger>() as i32,
            );
        }
    }
    let _ = stream;
}

fn drain_read(stream: &mut TcpStream) {
    let _ = stream.set_nonblocking(true);
    let mut buf = [0u8; 256];
    let start = Instant::now();
    let budget = if cfg!(windows) {
        Duration::from_millis(1000)
    } else {
        Duration::from_millis(250)
    };
    while start.elapsed() < budget {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
    }
}

fn read_request(stream: &mut TcpStream) -> Option<CapturedRequest> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        let n = stream.read(&mut tmp).ok()?;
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
                let n = stream.read(&mut tmp).ok()?;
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
