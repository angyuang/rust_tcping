use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};
use std::io::Write;

pub struct ProbeResult {
    pub success: bool,
    pub time_ms: f64,
    pub error: String,
}

/// Perform a TCP 3-way handshake to `addr` with a connect timeout.
/// The measured time is the duration of `connect_timeout`, which is the
/// kernel-side handshake latency (SYN -> SYN/ACK -> local ACK enqueue).
pub fn tcp_probe(addr: SocketAddr, timeout: Duration, force_send: bool) -> ProbeResult {
    let start = Instant::now();
    match TcpStream::connect_timeout(&addr, timeout) {
        Ok(mut stream) => {
            if force_send {
                let _ = stream.write_all(&[0u8]);
            }
            let _ = stream.shutdown(std::net::Shutdown::Both);
            let elapsed = start.elapsed();
            ProbeResult {
                success: true,
                time_ms: elapsed.as_secs_f64() * 1000.0,
                error: String::new(),
            }
        }
        Err(e) => ProbeResult {
            success: false,
            time_ms: timeout.as_secs_f64() * 1000.0,
            error: e.to_string(),
        },
    }
}

/// Resolve host:port to a single SocketAddr, honouring IPv4/IPv6 preference.
pub fn resolve(host: &str, port: u16, prefer_v4: bool, prefer_v6: bool) -> Option<SocketAddr> {
    let mut addrs: Vec<SocketAddr> = match (host, port).to_socket_addrs() {
        Ok(it) => it.collect(),
        Err(_) => return None,
    };
    if prefer_v6 {
        addrs.iter().find(|a| a.is_ipv6()).copied()
    } else if prefer_v4 {
        addrs.iter().find(|a| a.is_ipv4()).copied()
    } else {
        addrs.first().copied()
    }
}