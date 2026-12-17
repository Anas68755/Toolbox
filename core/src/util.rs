//! Small helpers shared by the tools.

use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Bytes in a human-readable form ("12 B", "3.4 MB"), like the original.
pub fn human_size(n: f64) -> String {
    let mut value = n;
    for unit in ["B", "KB", "MB", "GB", "TB", "PB"] {
        if value.abs() < 1024.0 {
            return if unit == "B" { format!("{} B", value as i64) } else { format!("{value:.1} {unit}") };
        }
        value /= 1024.0;
    }
    format!("{value:.1} EB")
}

/// Seconds as days/hours/minutes/seconds ("2d 3h 12m 5s"), like the original.
pub fn human_time(sec: u64) -> String {
    let (days, sec) = (sec / 86400, sec % 86400);
    let (hours, sec) = (sec / 3600, sec % 3600);
    let (minutes, seconds) = (sec / 60, sec % 60);
    let mut parts: Vec<String> = Vec::new();
    if days > 0 {
        parts.push(format!("{days}d"));
    }
    if hours > 0 || !parts.is_empty() {
        parts.push(format!("{hours}h"));
    }
    if minutes > 0 || !parts.is_empty() {
        parts.push(format!("{minutes}m"));
    }
    parts.push(format!("{seconds}s"));
    parts.join(" ")
}

/// The hash algorithms offered by the Checksum tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashAlgo {
    Md5,
    Sha1,
    Sha256,
    Sha512,
    Sha3_256,
    Blake2b,
}

impl HashAlgo {
    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "md5" => Ok(Self::Md5),
            "sha1" => Ok(Self::Sha1),
            "sha256" => Ok(Self::Sha256),
            "sha512" => Ok(Self::Sha512),
            "sha3_256" => Ok(Self::Sha3_256),
            "blake2b" => Ok(Self::Blake2b),
            other => Err(format!("unknown hash algorithm: {other}")),
        }
    }

    /// Hex digest of a file read in 1 MB batches; with `limit` only the first
    /// N bytes are read (the duplicate finder's prefix stage).
    pub fn hash_file(&self, path: &Path, limit: Option<u64>) -> Option<String> {
        use blake2::Blake2b512;
        use sha2::Digest as _;
        use md5::Md5;
        use sha1::Sha1;
        use sha2::{Sha256, Sha512};
        use sha3::Sha3_256;

        macro_rules! finish {
            ($hasher:expr) => {{
                let mut hasher = $hasher;
                let mut file = File::open(path).ok()?;
                let mut read: u64 = 0;
                let mut buf = vec![0u8; 1 << 20];
                loop {
                    let want = match limit {
                        None => buf.len(),
                        Some(l) => buf.len().min((l - read) as usize),
                    };
                    if want == 0 {
                        break;
                    }
                    let got = file.read(&mut buf[..want]).ok()?;
                    if got == 0 {
                        break;
                    }
                    hasher.update(&buf[..got]);
                    read += got as u64;
                }
                return Some(hex::encode(hasher.finalize()));
            }};
        }
        match self {
            Self::Md5 => finish!(Md5::new()),
            Self::Sha1 => finish!(Sha1::new()),
            Self::Sha256 => finish!(Sha256::new()),
            Self::Sha512 => finish!(Sha512::new()),
            Self::Sha3_256 => finish!(Sha3_256::new()),
            Self::Blake2b => finish!(Blake2b512::new()),
        }
    }
}

/// Python's `str.title()`: every letter after a non-letter becomes uppercase.
pub fn title_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_is_letter = false;
    for ch in s.chars() {
        let is_letter = ch.is_alphabetic();
        if is_letter && !prev_is_letter {
            out.extend(ch.to_uppercase());
        } else {
            out.extend(ch.to_lowercase());
        }
        prev_is_letter = is_letter;
    }
    out
}

/// The original tool is Python, so replacements written as `\1` still work:
/// back-references are translated to the Rust regex style (`$1`).
pub fn py_backrefs_to_rust(replace: &str) -> String {
    let mut out = String::with_capacity(replace.len());
    let mut chars = replace.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek().is_some_and(|next| next.is_ascii_digit()) {
            out.push('$');
        } else {
            out.push(ch);
        }
    }
    out
}

/// Cryptographically strong random bytes (the OS entropy source).
pub fn secure_random_bytes(buffer: &mut [u8]) -> Result<(), String> {
    getrandom::fill(buffer).map_err(|e| e.to_string())
}

/// Uniform random index in 0..n (rejection sampling, no modulo bias).
pub fn secure_range(n: usize) -> usize {
    assert!(n > 0 && n <= u32::MAX as usize);
    let limit = u32::MAX - (u32::MAX % n as u32);
    loop {
        let mut bytes = [0u8; 4];
        let _ = getrandom::fill(&mut bytes);
        let value = u32::from_be_bytes(bytes);
        if value < limit {
            return (value % n as u32) as usize;
        }
    }
}

pub fn secure_choose<T>(items: &[T]) -> &T {
    &items[secure_range(items.len())]
}

/// Fisher-Yates shuffle with the secure generator.
pub fn secure_shuffle<T>(items: &mut [T]) {
    for i in (1..items.len()).rev() {
        items.swap(i, secure_range(i + 1));
    }
}

/// Pick k of items without replacement (partial Fisher-Yates).
pub fn secure_sample<T: Clone>(items: &[T], k: usize) -> Vec<T> {
    let mut pool = items.to_vec();
    let take = k.min(pool.len());
    for i in 0..take {
        let j = i + secure_range(pool.len() - i);
        pool.swap(i, j);
    }
    pool.truncate(take);
    pool
}

/// Run an external command with a timeout, combining stdout and stderr,
/// like the original `run_cmd`. Output is read after the process ends, so
/// commands that write more than a pipe buffer while running would stall;
/// the callers so far (ping) stay far below that.
pub fn run_cmd(args: &[&str], timeout_secs: u64) -> (i32, String) {
    use std::io::Read;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let Some((program, rest)) = args.split_first() else {
        return (-1, String::from("empty command"));
    };
    let Ok(mut child) = std::process::Command::new(program)
        .args(rest)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    else {
        return (-1, format!("cannot run {program}"));
    };
    let (mut stdout, mut stderr) = match (child.stdout.take(), child.stderr.take()) {
        (Some(out), Some(err)) => (out, err),
        _ => {
            let _ = child.kill();
            return (-1, String::from("cannot capture output"));
        }
    };

    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let timed_out = loop {
        match child.try_wait() {
            Ok(Some(_)) => break false,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break true;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(_) => break true,
        }
    };

    let mut out = String::new();
    let _ = stdout.read_to_string(&mut out);
    let mut err = String::new();
    let _ = stderr.read_to_string(&mut err);
    let mut text = format!("{out}{err}");
    if timed_out {
        text.push_str(&format!("\n[timeout > {timeout_secs}s]"));
    }
    (-1 * timed_out as i32, text)
}
