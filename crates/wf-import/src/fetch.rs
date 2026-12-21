//! Network access behind a trait, so sync logic is testable offline.

use anyhow::{bail, Context, Result};
use std::io::Read;
use std::time::Duration;

pub trait Fetcher {
    fn get(&self, url: &str) -> Result<Vec<u8>>;
}

/// Generic client name only; no personal details leave the machine.
pub const USER_AGENT: &str = "wfsim/0.1 (local Warframe build simulator)";

pub struct HttpFetcher {
    agent: ureq::Agent,
}

impl HttpFetcher {
    pub fn new() -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(15))
            .timeout(Duration::from_secs(120))
            .user_agent(USER_AGENT)
            .build();
        HttpFetcher { agent }
    }
}

impl Default for HttpFetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl Fetcher for HttpFetcher {
    fn get(&self, url: &str) -> Result<Vec<u8>> {
        let mut last_err = None;
        for attempt in 0..3 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_secs(2 * attempt));
            }
            match self.agent.get(url).call() {
                Ok(resp) => {
                    let mut buf = Vec::new();
                    resp.into_reader()
                        .take(256 * 1024 * 1024)
                        .read_to_end(&mut buf)
                        .with_context(|| format!("reading {url}"))?;
                    return Ok(buf);
                }
                Err(ureq::Error::Status(code, _)) if code < 500 && code != 429 => {
                    bail!("GET {url}: HTTP {code}")
                }
                Err(e) => last_err = Some(e),
            }
        }
        Err(anyhow::anyhow!("GET {url}: {}", last_err.map(|e| e.to_string()).unwrap_or_default()))
    }
}

/// Percent-encodes a URL query component.
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Stable 64-bit FNV-1a, used to fingerprint the export index text.
pub fn fnv1a(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}
