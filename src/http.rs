use base64::Engine;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct HttpResult {
    pub success: bool,
    pub handshake_ms: f64,
    pub rcv_ms: f64,
    pub status: u16,
    pub bytes: usize,
    pub error: String,
}

/// Connect, send an HTTP request, read the full response.
pub fn http_probe(
    connect_host: &str,
    connect_port: u16,
    host_for_request: &str,
    document: Option<&str>,
    cmd: &str,
    using_proxy: bool,
    proxy_credentials: Option<&str>,
    timeout: Duration,
) -> HttpResult {
    let addr = match (connect_host, connect_port).to_socket_addrs() {
        Ok(mut it) => match it.next() {
            Some(a) => a,
            None => {
                return HttpResult {
                    success: false,
                    handshake_ms: 0.0,
                    rcv_ms: 0.0,
                    status: 0,
                    bytes: 0,
                    error: "DNS: no address found".to_string(),
                }
            }
        },
        Err(e) => {
            return HttpResult {
                success: false,
                handshake_ms: 0.0,
                rcv_ms: 0.0,
                status: 0,
                bytes: 0,
                error: format!("DNS: {}", e),
            }
        }
    };

    let hs_start = Instant::now();
    let mut stream = match TcpStream::connect_timeout(&addr, timeout) {
        Ok(s) => s,
        Err(e) => {
            return HttpResult {
                success: false,
                handshake_ms: timeout.as_secs_f64() * 1000.0,
                rcv_ms: 0.0,
                status: 0,
                bytes: 0,
                error: e.to_string(),
            }
        }
    };
    let handshake_ms = hs_start.elapsed().as_secs_f64() * 1000.0;

    let doc = document.unwrap_or("/");
    let doc_path = if doc.starts_with('/') {
        doc.to_string()
    } else {
        format!("/{}", doc)
    };

    let mut request = String::new();
    if using_proxy {
        if let Some(creds) = proxy_credentials {
            let encoded = base64::engine::general_purpose::STANDARD.encode(creds.as_bytes());
            request.push_str(&format!(
                "{} http://{}/{} HTTP/1.1\r\nConnection: close\r\nUser-Agent: tcping.exe (www.elifulkerson.com)\r\nProxy-Authorization: Basic {}\r\n\r\n",
                cmd, host_for_request, doc.trim_start_matches('/'), encoded
            ));
        } else {
            request.push_str(&format!(
                "{} http://{}/{} HTTP/1.1\r\nConnection: close\r\nUser-Agent: tcping.exe (www.elifulkerson.com)\r\n\r\n",
                cmd, host_for_request, doc.trim_start_matches('/')
            ));
        }
    } else if let Some(creds) = proxy_credentials {
        let encoded = base64::engine::general_purpose::STANDARD.encode(creds.as_bytes());
        request.push_str(&format!(
            "{} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nUser-Agent: tcping.exe (www.elifulkerson.com)\r\nProxy-Authorization: Basic {}\r\n\r\n",
            cmd, doc_path, host_for_request, encoded
        ));
    } else {
        request.push_str(&format!(
            "{} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nUser-Agent: tcping.exe (www.elifulkerson.com)\r\n\r\n",
            cmd, doc_path, host_for_request
        ));
    }

    if stream.write_all(request.as_bytes()).is_err() {
        return HttpResult {
            success: false,
            handshake_ms,
            rcv_ms: 0.0,
            status: 0,
            bytes: 0,
            error: "failed to send HTTP request".to_string(),
        };
    }

    let rcv_start = Instant::now();
    let mut total = 0usize;
    let mut buf = [0u8; 1024];
    let mut first_chunk: Vec<u8> = Vec::new();
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                total += n;
                if first_chunk.len() < 1024 {
                    let take = n.min(1024 - first_chunk.len());
                    first_chunk.extend_from_slice(&buf[..take]);
                }
            }
            Err(_) => break,
        }
    }
    let rcv_ms = rcv_start.elapsed().as_secs_f64() * 1000.0;

    let status = parse_status(&first_chunk);

    HttpResult {
        success: true,
        handshake_ms,
        rcv_ms,
        status,
        bytes: total,
        error: String::new(),
    }
}

fn parse_status(data: &[u8]) -> u16 {
    let text = String::from_utf8_lossy(data);
    let mut it = text.splitn(3, ' ');
    let _ = it.next();
    if let Some(code) = it.next() {
        let trimmed = code.trim();
        if let Ok(c) = trimmed.parse::<u16>() {
            return c;
        }
    }
    0
}