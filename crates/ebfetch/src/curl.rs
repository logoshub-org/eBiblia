// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Logos Hub Ltd
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `Fetch` through the system's `curl` program, for the command line and the weekly network tests: no HTTP or TLS in Rust, and the system's own certificate trust (the Mac's curl uses the
//! keychain; Linux's, the distribution's roots). Behind the `curl` feature, which the apps' builds leave off: they give
//! their own `Fetch` (and iOS does not let an app start a program).

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::fetch::{Fetch, FetchError, Progress};

/// Fetches with the `curl` on the path (or the one named).
pub struct CurlFetch {
    pub program: String,
    /// The longest a request may take in all.
    pub timeout: Duration,
}

impl Default for CurlFetch {
    fn default() -> CurlFetch {
        CurlFetch { program: "curl".into(), timeout: Duration::from_secs(600) }
    }
}

impl CurlFetch {
    fn command(&self, url: &str) -> Result<Command, FetchError> {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err(FetchError::Unavailable);
        }
        let mut command = Command::new(&self.program);
        command
            .args([
                "--silent",
                "--show-error",
                "--fail",
                "--location",
                "--proto",
                "=http,https",
                "--proto-redir",
                "=http,https",
            ])
            .args(["--connect-timeout", "30", "--speed-limit", "1", "--speed-time", "60"])
            .args(["--max-time", &self.timeout.as_secs().max(1).to_string()])
            // the status after the body's end, on its own last line of the errors
            .args(["--write-out", "%{stderr}\n%{http_code}\n"]);
        Ok(command)
    }
}

/// What curl's exit code and the HTTP status say went wrong.
fn error(exit: Option<i32>, status: u16, message: &str) -> FetchError {
    match (exit, status) {
        (_, 401 | 403 | 407) => FetchError::Denied,
        (Some(22), s) if s >= 400 => FetchError::Status(s),
        (Some(28), _) => FetchError::TimedOut,
        // the certificate or the TLS handshake refused
        (Some(35 | 51 | 53 | 54 | 58 | 59 | 60 | 66 | 77 | 80 | 82 | 83 | 90 | 91), _) => FetchError::Denied,
        (Some(1), _) => FetchError::Unavailable,
        _ => FetchError::Other(format!("curl: {}", message.trim())),
    }
}

/// The status curl wrote last, and the messages before it.
fn status_and_message(stderr: &str) -> (u16, String) {
    let mut lines: Vec<&str> = stderr.lines().filter(|l| !l.is_empty()).collect();
    let status = lines.last().and_then(|l| l.trim().parse().ok());
    if status.is_some() {
        lines.pop();
    }
    (status.unwrap_or(0), lines.join("\n"))
}

impl Fetch for CurlFetch {
    fn fetch(&self, url: &str, progress: Progress, cancelled: &dyn Fn() -> bool) -> Result<Vec<u8>, FetchError> {
        if cancelled() {
            return Err(FetchError::Cancelled);
        }
        let mut child = self
            .command(url)?
            .args(["--output", "-", "--", url])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| FetchError::Other(format!("{}: {e}", self.program)))?;
        let mut stdout = child.stdout.take().expect("piped");
        let mut stderr = child.stderr.take().expect("piped");
        let errors = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.read_to_string(&mut text);
            text
        });
        let mut body = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            if cancelled() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(FetchError::Cancelled);
            }
            match stdout.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    body.extend_from_slice(&chunk[..n]);
                    progress(body.len() as u64, None);
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(FetchError::Other(e.to_string()));
                }
            }
        }
        let exit = child.wait().map_err(|e| FetchError::Other(e.to_string()))?;
        let (status, message) = status_and_message(&errors.join().unwrap_or_default());
        if !exit.success() {
            return Err(error(exit.code(), status, &message));
        }
        Ok(body)
    }

    fn size(&self, url: &str) -> Option<u64> {
        let output = self.command(url).ok()?.args(["--head", "--", url]).stdin(Stdio::null()).output().ok()?;
        if !output.status.success() {
            return None;
        }
        // the last response's Content-Length, after any redirects
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|l| l.split_once(':'))
            .filter(|(k, _)| k.trim().eq_ignore_ascii_case("content-length"))
            .filter_map(|(_, v)| v.trim().parse().ok())
            .next_back()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors() {
        assert_eq!(error(Some(22), 404, ""), FetchError::Status(404));
        assert_eq!(error(Some(22), 403, ""), FetchError::Denied);
        assert_eq!(error(Some(28), 0, ""), FetchError::TimedOut);
        assert_eq!(error(Some(60), 0, ""), FetchError::Denied);
        assert!(matches!(error(Some(6), 0, "Could not resolve host"), FetchError::Other(m) if m.contains("resolve")));
        assert_eq!(
            status_and_message("curl: (22) The requested URL returned error: 404\n\n404\n"),
            (404, "curl: (22) The requested URL returned error: 404".into())
        );
    }

    #[test]
    fn not_http() {
        let curl = CurlFetch::default();
        assert_eq!(curl.fetch("ftp://ftp.example.org/x", &mut |_, _| {}, &|| false), Err(FetchError::Unavailable));
        assert_eq!(curl.fetch("-K/etc/passwd", &mut |_, _| {}, &|| false), Err(FetchError::Unavailable));
    }

    #[test]
    fn a_local_file_by_url_is_refused() {
        // only http and https: curl is told so too (--proto)
        let curl = CurlFetch::default();
        assert_eq!(curl.fetch("file:///etc/hosts", &mut |_, _| {}, &|| false), Err(FetchError::Unavailable));
    }
}
