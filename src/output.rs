use std::fs::{File, OpenOptions};
use std::io::Write;

/// Tee output: writes go to stdout and (optionally) to a log file.
pub struct Output {
    pub enabled: bool,
    pub logfile: Option<File>,
}

impl Output {
    pub fn new(tee: Option<&str>, append: bool) -> std::io::Result<Self> {
        let logfile = match tee {
            Some(path) => Some(
                OpenOptions::new()
                    .create(true)
                    .write(true)
                    .append(append)
                    .truncate(!append)
                    .open(path)?,
            ),
            None => None,
        };
        Ok(Output { enabled: true, logfile })
    }

    pub fn pf(&mut self, line: &str) {
        if !self.enabled {
            return;
        }
        print!("{}", line);
        let _ = std::io::stdout().flush();
        if let Some(f) = &mut self.logfile {
            let _ = f.write_all(line.as_bytes());
            let _ = f.flush();
        }
    }

    pub fn enable(&mut self, on: bool) {
        self.enabled = on;
    }
}