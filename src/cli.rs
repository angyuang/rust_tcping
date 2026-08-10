use clap::Parser;

/// tcping - simulate "ping" over tcp by establishing a connection to network hosts.
#[derive(Parser, Debug)]
#[command(
    name = "tcping",
    version,
    disable_version_flag = true,
    about = "simulate \"ping\" over tcp by establishing a connection to network hosts"
)]
pub struct Cli {
    /// Prefer using IPv4
    #[arg(short = '4')]
    pub ipv4: bool,

    /// Prefer using IPv6
    #[arg(short = '6')]
    pub ipv6: bool,

    /// ping continuously until stopped via control-c
    #[arg(short = 't')]
    pub continuous: bool,

    /// send <count> pings and then stop. Default 4.
    #[arg(short = 'n', default_value = "4")]
    pub count: u64,

    /// Wait <interval> seconds between pings. Default 1. Decimals permitted.
    #[arg(short = 'i', default_value = "1")]
    pub interval: f64,

    /// Wait <interval> seconds for a response. Default 2. Decimals permitted.
    #[arg(short = 'w', default_value = "2")]
    pub timeout: f64,

    /// include date and time on every output line
    #[arg(short = 'd')]
    pub timestamp: bool,

    /// Force sending at least one byte in addition to making the connection.
    #[arg(short = 'f')]
    pub force_send: bool,

    /// Give up after <count> failed pings.
    #[arg(short = 'g', default_value = "0")]
    pub giveup: u64,

    /// Enable audible beeps. 1=on down, 2=on up, 3=on change, 4=always
    #[arg(short = 'b')]
    pub beep: Option<u8>,

    /// only show output on a changed state
    #[arg(short = 'c')]
    pub changes_only: bool,

    /// Every <count> pings, perform a new DNS lookup for the host in case it changed. -1 = never re-look-up.
    #[arg(short = 'r', default_value = "-1")]
    pub relookup: i64,

    /// Exit immediately upon a success.
    #[arg(short = 's')]
    pub exit_on_success: bool,

    /// Print version and exit.
    #[arg(short = 'v', action = clap::ArgAction::SetTrue)]
    pub version: bool,

    /// Calculate jitter (difference between last response time and historical average).
    #[arg(short = 'j')]
    pub jitter: bool,

    /// Calculate jitter with a rolling average of <depth> prior values.
    #[arg(long = "js", value_name = "depth")]
    pub jitter_depth: Option<usize>,

    /// Duplicate output to <filename>.
    #[arg(long = "tee", value_name = "filename")]
    pub tee: Option<String>,

    /// When using --tee, append to rather than overwrite the output file.
    #[arg(long = "append")]
    pub append: bool,

    /// Treat the "destination" option as a filename of targets.
    #[arg(long = "file")]
    pub file: bool,

    /// include a header with the command line arguments and timestamp.
    #[arg(long = "header")]
    pub header: bool,

    // ---- HTTP MODE OPTIONS ----
    /// Use "http" mode: GET the document and return size, http code, kbit/s.
    #[arg(short = 'h')]
    pub http: bool,

    /// In "http" mode, include the target URL on each output line.
    #[arg(short = 'u')]
    pub include_url: bool,

    /// Use POST instead of GET in http mode.
    #[arg(long = "post")]
    pub post: bool,

    /// Use HEAD instead of GET in http mode.
    #[arg(long = "head")]
    pub head: bool,

    /// Shorthand to invoke "http" mode for consistency's sake.
    #[arg(long = "get")]
    pub get: bool,

    /// Connect to <proxyserver> to request the url rather than the server in the url.
    #[arg(long = "proxy-server", value_name = "proxyserver")]
    pub proxy_server: Option<String>,

    /// Specify the numeric TCP port of the proxy server. Defaults to 3128.
    #[arg(long = "proxy-port", value_name = "port", default_value = "3128")]
    pub proxy_port: u16,

    /// Specify a username:password pair sent as 'Proxy-Authorization: Basic' header.
    #[arg(long = "proxy-credentials", value_name = "username:password")]
    pub proxy_credentials: Option<String>,

    /// A DNS name, an IP address, or (in "http" mode) a URL.
    pub destination: Option<String>,

    /// A numeric TCP port, 1-65535. If not specified, defaults to 80.
    pub port: Option<u16>,
}

impl Cli {
    pub fn http_mode(&self) -> bool {
        self.http || self.get || self.post || self.head
    }

    pub fn http_cmd(&self) -> HttpCmd {
        if self.post {
            HttpCmd::Post
        } else if self.head {
            HttpCmd::Head
        } else {
            HttpCmd::Get
        }
    }

    pub fn jitter_enabled(&self) -> bool {
        self.jitter || self.jitter_depth.is_some()
    }

    pub fn jitter_depth_val(&self) -> usize {
        self.jitter_depth.unwrap_or(0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HttpCmd {
    Get,
    Head,
    Post,
}

impl HttpCmd {
    pub fn as_str(&self) -> &'static str {
        match self {
            HttpCmd::Get => "GET",
            HttpCmd::Head => "HEAD",
            HttpCmd::Post => "POST",
        }
    }
}

/// Pre-process argv so that `-js` and `-js5` are rewritten to the long form `--js`.
pub fn preprocess_args(args: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out = Vec::new();
    for a in args {
        if a == "-js" {
            out.push("--js".to_string());
        } else if a.starts_with("-js") && a.len() > 3 && !a.starts_with("--") {
            out.push("--js".to_string());
            out.push(a[3..].to_string());
        } else {
            out.push(a);
        }
    }
    out
}