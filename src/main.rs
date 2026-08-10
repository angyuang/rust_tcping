mod cli;
mod http;
mod output;
mod probe;

use clap::Parser;
use cli::Cli;
use output::Output;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

fn main() {
    let raw: Vec<String> = std::env::args().collect();
    let normalised = cli::preprocess_args(raw.into_iter());
    let cli = Cli::parse_from(normalised.iter());

    if cli.version {
        println!("tcping 0.39 (Rust port)");
        return;
    }

    let dest = match cli.destination.as_deref() {
        Some(d) => d.to_string(),
        None => {
            eprintln!("Error: a destination (host or file) is required.");
            std::process::exit(1);
        }
    };

    let port = cli.port.unwrap_or(80);
    if !(1..=65535).contains(&port) {
        eprintln!("Error: port must be in 1..=65535");
        std::process::exit(1);
    }

    // Ctrl-C handling
    let stop_flag = Arc::new(AtomicBool::new(false));
    let pressed_once = Arc::new(AtomicBool::new(false));
    {
        let sf = stop_flag.clone();
        let po = pressed_once.clone();
        let _ = ctrlc::set_handler(move || {
            if po.swap(true, Ordering::SeqCst) {
                println!("Wow, you really mean it.  I'm sorry... I'll stop now. :(");
                std::process::exit(1);
            }
            println!("Control-C");
            sf.store(true, Ordering::SeqCst);
        });
    }

    let mut out = match Output::new(cli.tee.as_deref(), cli.append) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("Error opening tee file: {}", e);
            std::process::exit(1);
        }
    };

    if cli.header {
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        out.pf(&format!(
            "tcping {} - Ping started at {}\n",
            std::env::args().collect::<Vec<_>>().join(" "),
            now
        ));
    }

    let exit_code = if cli.file {
        run_file_mode(&cli, &mut out, &stop_flag)
    } else {
        run_single(&cli, &mut out, &stop_flag, &dest, port)
    };
    std::process::exit(exit_code);
}

fn parse_target_line(line: &str) -> Option<(String, u16)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let mut it = line.split_whitespace();
    let host = it.next()?.to_string();
    let port = it.next().and_then(|p| p.parse::<u16>().ok()).unwrap_or(80);
    Some((host, port))
}

fn run_file_mode(cli: &Cli, out: &mut Output, stop: &Arc<AtomicBool>) -> i32 {
    let path = cli.destination.as_deref().unwrap();
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            out.pf(&format!("Could not read targets file: {}\n", e));
            return 1;
        }
    };
    for line in content.lines() {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        if let Some((host, port)) = parse_target_line(line) {
            out.pf(&format!("--- Pinging {}:{} ---\n", host, port));
            run_single(cli, out, stop, &host, port);
        }
    }
    0
}

fn run_single(
    cli: &Cli,
    out: &mut Output,
    stop: &Arc<AtomicBool>,
    dest: &str,
    port: u16,
) -> i32 {
    let http_mode = cli.http_mode();
    let timeout = Duration::from_secs_f64(cli.timeout);
    let interval = Duration::from_secs_f64(cli.interval);
    let times_to_ping: i64 = if cli.continuous { -1 } else { cli.count as i64 };

    let (host_for_dns, document) = if http_mode {
        if let Some(slash) = dest.find('/') {
            (dest[..slash].to_string(), Some(dest[slash + 1..].to_string()))
        } else {
            (dest.to_string(), None)
        }
    } else {
        (dest.to_string(), None)
    };

    // 决定实际要连接的主机和端口 (代理模式 vs 直连模式)
    let (connect_host, connect_port, using_proxy) = match &cli.proxy_server {
        Some(ps) => (ps.clone(), cli.proxy_port, true),
        None => (host_for_dns.clone(), port, false),
    };

    // HTTP 模式头部输出
    if http_mode {
        let doc_name = document.clone().unwrap_or_default();
        out.pf(&format!("\n** Requesting {} from {}:\n", doc_name, host_for_dns));
        out.pf("(for various reasons, kbit/s is an approximation)\n\n");
    }

    // statistics
    let mut number_of_pings: u64 = 0;
    let mut running_total_ms: f64 = 0.0;
    let mut lowest_ping: f64 = 50000.0;
    let mut max_ping: f64 = 0.0;
    let mut running_total_ms_http: f64 = 0.0;
    let mut lowest_ping_http: f64 = 50000.0;
    let mut max_ping_http: f64 = 0.0;
    let mut success_counter: u64 = 0;
    let mut failure_counter: u64 = 0;
    let mut deferred_counter: u64 = 0;
    let mut sequential_failure_counter: u64 = 0;
    let mut loopcounter: i64 = 0;

    let jitter_sample_size = cli.jitter_depth_val();
    let mut jitterbuffer: Vec<f64> = vec![0.0; jitter_sample_size.max(1)];
    let mut http_jitterbuffer: Vec<f64> = vec![0.0; jitter_sample_size.max(1)];
    let mut jitterpos: usize = 0;
    let mut running_total_abs_jitter: f64 = 0.0;
    let mut lowest_abs_jitter: f64 = 50000.0;
    let mut max_abs_jitter: f64 = 0.0;
    let mut running_total_abs_http_jitter: f64 = 0.0;
    let mut lowest_abs_http_jitter: f64 = 50000.0;
    let mut max_abs_http_jitter: f64 = 0.0;

    let mut beep_flag: Option<bool> = None;
    let mut last_cycle_success: Option<bool> = None;
    let mut number_same_cycles: u64 = 0;

    let mut current_addr: Option<std::net::SocketAddr> = None;
    let mut have_valid_target;

    // 解析目标应为 connect_host 和 connect_port
    match probe::resolve(&connect_host, connect_port, cli.ipv4, cli.ipv6) {
        Some(a) => {
            current_addr = Some(a);
            have_valid_target = true;
        }
        None => {
            if cli.relookup == -1 {
                out.pf(&format!("DNS: Could not find host - {}, aborting\n", connect_host));
                return 3;
            }
            have_valid_target = false;
        }
    }

    while (loopcounter < times_to_ping || times_to_ping == -1) && !stop.load(Ordering::SeqCst) {
        if cli.relookup != -1 && number_of_pings > 0 && (number_of_pings as i64) % cli.relookup == 0 {
            match probe::resolve(&connect_host, connect_port, cli.ipv4, cli.ipv6) {
                Some(a) => {
                    current_addr = Some(a);
                    have_valid_target = true;
                    out.pf(&format!("DNS: {} is {}\n", connect_host, a));
                }
                None => {
                    out.pf(&format!("DNS: Could not find host - {}\n", connect_host));
                    have_valid_target = false;
                }
            }
        } else if !have_valid_target {
            if let Some(a) = probe::resolve(&connect_host, connect_port, cli.ipv4, cli.ipv6) {
                current_addr = Some(a);
                have_valid_target = true;
                out.pf(&format!("DNS: {} is {}\n", connect_host, a));
            }
        }

        if cli.timestamp {
            let now = chrono::Local::now();
            out.pf(&format!("{} {} ", now.format("%Y:%m:%d"), now.format("%H:%M:%S")));
        }

        if !have_valid_target || current_addr.is_none() {
            out.pf("No host to ping.\n");
            deferred_counter += 1;
            sleep_remaining(interval, Duration::ZERO);
            loopcounter += 1;
            continue;
        }

        let addr = current_addr.unwrap();
        let display_ip = addr.ip().to_string();

        let mut success;
        let mut response_time: f64;
        let mut http_response_time: f64 = 0.0;
        let mut http_status: u16 = 0;
        let mut bytes_received: usize = 0;

        if !http_mode {
            let r = probe::tcp_probe(addr, timeout, cli.force_send);
            response_time = r.time_ms;
            success = r.success;
            if success {
                success_counter += 1;
                sequential_failure_counter = 0;
            } else {
                failure_counter += 1;
                sequential_failure_counter += 1;
            }
        } else {
            let r = http::http_probe(
                &connect_host,
                connect_port,
                &host_for_dns,
                document.as_deref(),
                cli.http_cmd().as_str(),
                using_proxy,
                cli.proxy_credentials.as_deref(),
                timeout,
            );
            response_time = r.handshake_ms;
            http_response_time = r.rcv_ms;
            success = r.success;
            http_status = r.status;
            bytes_received = r.bytes;
            if success {
                success_counter += 1;
                sequential_failure_counter = 0;
            } else {
                failure_counter += 1;
                sequential_failure_counter += 1;
            }
        }

        number_of_pings += 1;

        // changes-only suppression
        let mut suppressed = false;
        if cli.changes_only {
            match (last_cycle_success, success) {
                (Some(prev), cur) if prev == cur => {
                    suppressed = true;
                    number_same_cycles += 1;
                    out.enable(false);
                }
                _ => {
                    out.enable(true);
                    if number_of_pings > 1 {
                        out.pf(&format!(
                            "({} {})\n",
                            number_same_cycles,
                            if last_cycle_success == Some(true) { "successful" } else { "unsuccessful" }
                        ));
                    }
                    number_same_cycles = 0;
                }
            }
            last_cycle_success = Some(success);
        }

        let host_label = if cli.include_url && http_mode { host_for_dns.clone() } else { display_ip.clone() };
        // 显示的端口应为 connect_port (代理端口或目标端口)
        out.pf(&format!("Probing {}:{}/tcp - ", host_label, connect_port));

        if success {
            if http_mode {
                out.pf("HTTP is open");
            } else {
                out.pf("Port is open");
            }
            running_total_ms += response_time;
            if response_time < lowest_ping { lowest_ping = response_time; }
            if response_time > max_ping { max_ping = response_time; }
            if http_mode {
                running_total_ms_http += http_response_time;
                if http_response_time < lowest_ping_http { lowest_ping_http = http_response_time; }
                if http_response_time > max_ping_http { max_ping_http = http_response_time; }
            }
            let do_beep = matches!(cli.beep, Some(4)) || matches!(cli.beep, Some(2)) || (matches!(cli.beep, Some(3)) && beep_flag == Some(false));
            if do_beep {
                out.pf(" *\x07");
            }
            beep_flag = Some(true);
        } else {
            let do_beep = matches!(cli.beep, Some(4)) || matches!(cli.beep, Some(1)) || (matches!(cli.beep, Some(3)) && beep_flag == Some(true));
            if do_beep {
                out.pf(" \x07*\x07*");
            }
            beep_flag = Some(false);
            out.pf("No response");
        }

        out.pf(&format!(" - time={:.3}ms ", response_time));

        if http_mode && success {
            if cli.include_url {
                if let Some(doc) = document.as_deref() {
                    out.pf(&format!("page:http://{}/{} ", host_for_dns, doc));
                } else {
                    out.pf(&format!("page:http://{} ", host_for_dns));
                }
            }
            let bps = if http_response_time > 0.0 { (bytes_received as f64 * 1000.0 / http_response_time) * 8.0 / 1000.0 } else { 0.0 };
            out.pf(&format!("rcv_time={:.3} status={} bytes={} kbit/s=~{:.3} ", http_response_time, http_status, bytes_received, bps));
        }

        // jitter calculation
        if cli.jitter_enabled() && success_counter > 1 {
            let current_jitter = if jitter_sample_size == 0 {
                response_time - ((running_total_ms - response_time) / (success_counter - 1) as f64)
            } else {
                let mut j = 0.0;
                let limit = jitter_sample_size.min((success_counter - 1) as usize);
                for x in 0..limit {
                    j += jitterbuffer[x];
                }
                response_time - (j / limit as f64)
            };
            out.pf(&format!("jitter={:.3} ", current_jitter));
            let absj = current_jitter.abs();
            if absj > max_abs_jitter { max_abs_jitter = absj; }
            if absj < lowest_abs_jitter { lowest_abs_jitter = absj; }
            running_total_abs_jitter += absj;

            if http_mode {
                let current_http_jitter = if jitter_sample_size == 0 {
                    http_response_time - ((running_total_ms_http - http_response_time) / (success_counter - 1) as f64)
                } else {
                    let mut j = 0.0;
                    let limit = jitter_sample_size.min((success_counter - 1) as usize);
                    for x in 0..limit {
                        j += http_jitterbuffer[x];
                    }
                    http_response_time - (j / limit as f64)
                };
                out.pf(&format!("rcv_jitter={:.3} ", current_http_jitter));
                let absjh = current_http_jitter.abs();
                if absjh > max_abs_http_jitter { max_abs_http_jitter = absjh; }
                if absjh < lowest_abs_http_jitter { lowest_abs_http_jitter = absjh; }
                running_total_abs_http_jitter += absjh;
            }
        }

        if success && jitter_sample_size > 0 {
            jitterbuffer[jitterpos] = response_time;
            http_jitterbuffer[jitterpos] = http_response_time;
            jitterpos += 1;
            if jitterpos == jitter_sample_size {
                jitterpos = 0;
            }
        }

        out.pf("\n");

        if cli.changes_only && suppressed {
            out.enable(true);
        }

        loopcounter += 1;

        if loopcounter == times_to_ping {
            break;
        }
        if cli.exit_on_success && success_counter > 0 {
            break;
        }
        if cli.giveup != 0 && sequential_failure_counter >= cli.giveup {
            break;
        }

        let probe_dur = Duration::from_secs_f64(response_time / 1000.0);
        sleep_remaining(interval, probe_dur);
    }

    out.enable(true);

    let stats_label = if have_valid_target {
        if let Some(a) = current_addr { a.ip().to_string() } else { connect_host.clone() }
    } else {
        connect_host.clone()
    };

    out.pf(&format!("\nPing statistics for {}:{}\n", stats_label, connect_port));
    out.pf(&format!("     {} probes sent. \n", number_of_pings));
    let fail_percent = if success_counter + failure_counter > 0 {
        100.0 * failure_counter as f64 / (success_counter + failure_counter) as f64
    } else {
        0.0
    };
    out.pf(&format!(
        "     {} successful, {} failed.  ({:.2}% fail)\n",
        success_counter, failure_counter, fail_percent
    ));
    if deferred_counter > 0 {
        out.pf(&format!("     {} skipped due to failed DNS lookup.\n", deferred_counter));
    }

    if success_counter > 0 {
        if failure_counter > 0 {
            out.pf("Approximate trip times in milli-seconds (successful connections only):\n");
        } else {
            out.pf("Approximate trip times in milli-seconds:\n");
        }
        out.pf(&format!(
            "     Minimum = {:.3}ms, Maximum = {:.3}ms, Average = {:.3}ms\n",
            lowest_ping, max_ping, running_total_ms / success_counter as f64
        ));

        if http_mode {
            out.pf("Approximate download times in milli-seconds:\n");
            out.pf(&format!(
                "     Minimum = {:.3}ms, Maximum = {:.3}ms, Average = {:.3}ms\n",
                lowest_ping_http, max_ping_http, running_total_ms_http / success_counter as f64
            ));
        }

        if cli.jitter_enabled() && success_counter > 1 {
            out.pf("Jitter:\n");
            out.pf(&format!(
                "     Minimum = {:.3}ms, Maximum = {:.3}ms, Average = {:.3}ms\n",
                lowest_abs_jitter, max_abs_jitter, running_total_abs_jitter / (success_counter - 1) as f64
            ));
            if http_mode {
                out.pf("HTTP response jitter:\n");
                out.pf(&format!(
                    "     Minimum = {:.3}ms, Maximum = {:.3}ms, Average = {:.3}ms\n",
                    lowest_abs_http_jitter, max_abs_http_jitter, running_total_abs_http_jitter / (success_counter - 1) as f64
                ));
            }
        }
    } else {
        out.pf("Was unable to connect, cannot provide trip statistics.\n");
    }

    if success_counter == 0 {
        1
    } else if failure_counter > 0 {
        2
    } else {
        0
    }
}

fn sleep_remaining(interval: Duration, already: Duration) {
    if already >= interval {
        return;
    }
    let remaining = interval - already;
    let mut elapsed = Duration::ZERO;
    let chunk = Duration::from_millis(10);
    while elapsed < remaining {
        let step = chunk.min(remaining - elapsed);
        std::thread::sleep(step);
        elapsed += step;
    }
}