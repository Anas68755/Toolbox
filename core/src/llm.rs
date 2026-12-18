//! Local LLM: the zero-dependency GGUF header reader + tensor scan, the RAM
//! estimator, llama-server flag builders, the OpenAI-compatible SSE chat
//! stream with the thinking-block filter, and the agent tool belt
//! (path-guarded file access, web search/fetch, guarded command runner).

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::api_tools::html_unescape;
use crate::net_tools::http_json;

// ─── GGUF value-type table (v2/v3 layout) ────────────────────────────────────

/// (struct format, byte size); str = 8, arr = 9 are handled separately.
fn gguf_value_spec(vt: u32) -> Option<(&'static str, usize)> {
    Some(match vt {
        0 => ("u8", 1),
        1 => ("i8", 1),
        2 => ("u16", 2),
        3 => ("i16", 2),
        4 => ("u32", 4),
        5 => ("i32", 4),
        6 => ("f32", 4),
        7 => ("bool", 1),
        10 => ("u64", 8),
        11 => ("i64", 8),
        12 => ("f64", 8),
        _ => return None,
    })
}

/// GGML tensor type → (elements per block, bytes per block) — the original's
/// `_GGML_TSIZE` table; theoretical sizes for the RAM estimate.
fn ggml_tsize(ttype: u32) -> Option<(u64, u64)> {
    Some(match ttype {
        0 => (1, 4), 1 => (1, 2), 2 => (32, 18), 3 => (32, 20), 6 => (32, 22),
        7 => (32, 24), 8 => (32, 34), 9 => (32, 36), 10 => (256, 84),
        11 => (256, 110), 12 => (256, 144), 13 => (256, 176), 14 => (256, 210),
        15 => (256, 292), 16 => (256, 66), 17 => (256, 74), 18 => (256, 93),
        19 => (256, 50), 20 => (32, 20), 21 => (256, 109), 22 => (256, 97),
        23 => (256, 72), 24 => (256, 56), 25 => (1, 2), 28 => (32, 17),
        _ => return None,
    })
}

/// `general.file_type` → quantization label (the original's short map).
pub fn gguf_file_type(ft: i64) -> &'static str {
    match ft {
        0 => "F32", 1 => "F16", 2 => "Q4_0", 3 => "Q4_1", 7 => "Q8_0",
        8 => "Q5_0", 9 => "Q5_1", 10 => "Q2_K", 11 => "Q3_K_S", 12 => "Q3_K_M",
        13 => "Q3_K_L", 14 => "Q4_K_S", 15 => "Q4_K_M", 16 => "Q5_K_S",
        17 => "Q5_K_M", 18 => "Q6_K", 19 => "IQ2_XXS", 20 => "IQ2_XS",
        21 => "Q2_K_S", 22 => "IQ3_XS", 23 => "IQ3_XXS", 24 => "IQ1_S",
        25 => "IQ4_NL", 26 => "IQ3_S", 27 => "IQ3_M", 28 => "IQ2_S",
        29 => "IQ2_M", 30 => "IQ4_XS", 31 => "IQ1_M", 32 => "BF16",
        _ => "?",
    }
}

#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct GgufMeta {
    pub name: String,
    pub arch: String,
    pub quant: String,
    pub ctx: u64,
    pub layers: u64,
    pub embed: u64,
    pub vocab: u64,
    pub size_label: String,
}

struct GgufReader<R: Read> {
    inner: R,
}

impl<R: Read> GgufReader<R> {
    fn u64_le(&mut self) -> std::io::Result<u64> {
        let mut buf = [0u8; 8];
        self.inner.read_exact(&mut buf)?;
        Ok(u64::from_le_bytes(buf))
    }
    fn u32_le(&mut self) -> std::io::Result<u32> {
        let mut buf = [0u8; 4];
        self.inner.read_exact(&mut buf)?;
        Ok(u32::from_le_bytes(buf))
    }
    fn string(&mut self) -> std::io::Result<String> {
        let n = self.u64_le()?;
        if n > 8 * 1024 * 1024 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "gguf: string too long"));
        }
        let mut buf = vec![0u8; n as usize];
        self.inner.read_exact(&mut buf)?;
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }
    /// Read one value (recursing for arrays); `budget` bounds string reads.
    fn value(&mut self, vt: u32, budget: &mut i64) -> std::io::Result<Value> {
        if vt == 8 {
            Ok(Value::String(self.string()?))
        } else if vt == 9 {
            let et = self.u32_le()?;
            let cnt = self.u64_le()?;
            if let Some((fmt, size)) = gguf_value_spec(et) {
                let _ = fmt;
                let skip = (cnt as u64)
                    .saturating_mul(size as u64)
                    .min(u64::MAX);
                let mut remaining = skip;
                let mut buf = [0u8; 4096];
                while remaining > 0 {
                    let take = remaining.min(buf.len() as u64) as usize;
                    self.inner.read_exact(&mut buf[..take])?;
                    remaining -= take as u64;
                }
                return Ok(json!(format!("array[{cnt}]")));
            }
            if cnt > 4 {
                return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "gguf: big string array"));
            }
            let mut items = Vec::new();
            for _ in 0..cnt {
                if *budget <= 0 {
                    return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "gguf: budget exhausted"));
                }
                *budget -= 1;
                items.push(self.value(et, budget)?);
            }
            Ok(Value::Array(items))
        } else {
            let (fmt, size) = gguf_value_spec(vt)
                .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "gguf: bad value type"))?;
            let mut buf = vec![0u8; size];
            self.inner.read_exact(&mut buf)?;
            Ok(match fmt {
                "u8" => json!(buf[0]),
                "i8" => json!(buf[0] as i8),
                "u16" => json!(u16::from_le_bytes([buf[0], buf[1]])),
                "i16" => json!(i16::from_le_bytes([buf[0], buf[1]])),
                "u32" => json!(u32::from_le_bytes(buf[..4].try_into().unwrap())),
                "i32" => json!(i32::from_le_bytes(buf[..4].try_into().unwrap())),
                "f32" => json!(f32::from_le_bytes(buf[..4].try_into().unwrap())),
                "bool" => json!(buf[0] != 0),
                "u64" => json!(u64::from_le_bytes(buf.try_into().unwrap())),
                "i64" => json!(i64::from_le_bytes(buf.try_into().unwrap())),
                "f64" => json!(f64::from_le_bytes(buf.try_into().unwrap())),
                _ => Value::Null,
            })
        }
    }
}

/// Read the GGUF header without loading the model — name, arch, quant,
/// context, layers, embedding width, vocabulary. Tolerates corruption and
/// returns what it managed to parse.
pub fn read_gguf_metadata(path: &Path) -> GgufMeta {
    let mut out = GgufMeta::default();
    let Ok(mut file) = std::fs::File::open(path) else { return out };
    let mut head = [0u8; 24];
    if file.read_exact(&mut head).is_err() || &head[..4] != b"GGUF" {
        return out;
    }
    let mut reader = GgufReader { inner: file };
    let _version = u32::from_le_bytes(head[4..8].try_into().unwrap());
    let _tensors = u64::from_le_bytes(head[8..16].try_into().unwrap());
    let kv_count = u64::from_le_bytes(head[16..24].try_into().unwrap());
    let mut budget = 4096i64;
    let mut scanned = 0u64;
    while scanned < 64 && scanned < kv_count {
        scanned += 1;
        let Ok(key) = reader.string() else { break };
        let Ok(vt) = reader.u32_le() else { break };
        let value = match reader.value(vt, &mut budget) {
            Ok(v) => v,
            Err(_) => break,
        };
        match key.as_str() {
            "general.name" => out.name = value.as_str().unwrap_or("").to_string(),
            "general.architecture" => out.arch = value.as_str().unwrap_or("").to_string(),
            "general.file_type" => {
                out.quant = gguf_file_type(value.as_i64().unwrap_or(-1)).to_string();
            }
            "general.size_label" => out.size_label = value.as_str().unwrap_or("").to_string(),
            _ => {
                let arch_prefix = format!("{}.", out.arch);
                if out.arch.is_empty() || !key.starts_with(&arch_prefix) {
                    continue;
                }
                match key.trim_start_matches(&arch_prefix) {
                    "context_length" => out.ctx = value.as_u64().unwrap_or(0),
                    "block_count" => out.layers = value.as_u64().unwrap_or(0),
                    "embedding_length" => out.embed = value.as_u64().unwrap_or(0),
                    "vocab_size" => out.vocab = value.as_u64().unwrap_or(0),
                    _ => {}
                }
            }
        }
    }
    out
}

// ─── Tensor scan (MoE detection + theoretical weight sizes) ──────────────────

#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct TensorScan {
    pub experts: u64,
    pub experts_used: u64,
    pub kv_heads: u64,
    pub key_length: u64,
    pub kv_width: u64,
    pub tensor_bytes: u64,
    pub expert_bytes: u64,
}

/// Scan the full metadata section and every tensor entry: expert counts,
/// KV width (heads × key length, for GQA-aware context estimates) and the
/// theoretical size of all weights / the 3-D `.ffn_` expert tensors.
/// A corrupted or unknown-typed file yields an empty scan.
pub fn scan_gguf_tensors(path: &Path) -> TensorScan {
    let mut out = TensorScan::default();
    let Ok(mut file) = std::fs::File::open(path) else { return out };
    let mut head = [0u8; 24];
    if file.read_exact(&mut head).is_err() || &head[..4] != b"GGUF" {
        return out;
    }
    let version = u32::from_le_bytes(head[4..8].try_into().unwrap());
    let n_tensors = u64::from_le_bytes(head[8..16].try_into().unwrap());
    let kv_count = u64::from_le_bytes(head[16..24].try_into().unwrap());
    if version < 2 || kv_count > 4096 || n_tensors > 20000 {
        return out;
    }
    let mut reader = GgufReader { inner: file };
    let mut arch = String::new();
    for _ in 0..kv_count {
        let Ok(key) = reader.string() else { return out };
        let Ok(vt) = reader.u32_le() else { return out };
        if key == "general.architecture" {
            if vt == 8 {
                arch = reader.string().unwrap_or_default();
            } else {
                let mut budget = 0i64;
                let _ = reader.value(vt, &mut budget);
            }
            continue;
        }
        let is_expert_count = !arch.is_empty() && key == format!("{arch}.expert_count");
        let is_experts_used = !arch.is_empty() && key == format!("{arch}.expert_used_count");
        let is_kv_heads = key.ends_with(".attention.head_count_kv");
        let is_key_length = key.ends_with(".attention.key_length");
        if is_expert_count || is_experts_used || is_kv_heads || is_key_length {
            let mut budget = 16i64;
            let value = match reader.value(vt, &mut budget) {
                Ok(v) => v,
                Err(_) => return out,
            };
            let n = value.as_i64().unwrap_or(0) as u64;
            if is_expert_count {
                out.experts = n;
            } else if is_experts_used {
                out.experts_used = n;
            } else if is_kv_heads {
                out.kv_heads = n;
            } else {
                out.key_length = n;
            }
        } else {
            let mut budget = 0i64;
            if reader.value(vt, &mut budget).is_err() {
                return out;
            }
        }
    }
    if out.kv_heads > 0 && out.key_length > 0 {
        out.kv_width = out.kv_heads * out.key_length;
    }
    for _ in 0..n_tensors {
        let Ok(_name) = reader.string() else { return out };
        let Ok(n_dims) = reader.u32_le() else { return out };
        if n_dims > 8 {
            return out;
        }
        let mut dims = Vec::with_capacity(n_dims as usize);
        for _ in 0..n_dims {
            match reader.u64_le() {
                Ok(d) => dims.push(d),
                Err(_) => return out,
            }
        }
        let Ok(ttype) = reader.u32_le() else { return out };
        if reader.u64_le().is_err() {
            return out; // tensor offset — not needed
        }
        let Some((elems, bytes)) = ggml_tsize(ttype) else {
            return out; // unknown tensor type — whole scan abandoned like the original
        };
        let numel: u64 = dims.iter().product();
        let nb = numel.div_ceil(elems) * bytes;
        out.tensor_bytes += nb;
        if n_dims == 3 && _name.contains(".ffn_") {
            out.expert_bytes += nb;
        }
    }
    out
}

// ─── RAM estimator ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, serde::Serialize)]
pub struct RamEstimate {
    pub moe: bool,
    pub experts: u64,
    pub experts_used: u64,
    pub kv: u64,
    pub resident: u64,
    pub full: u64,
    pub tok_bytes: u64,
    pub tok_lo: f64,
    pub tok_hi: f64,
}

/// The unit-less RAM estimate driving the "Estimated RAM" lines.
pub fn estimate_ram(
    meta: &GgufMeta,
    scan: &TensorScan,
    file_size: u64,
    _lowram: bool,
    kv_q: &str,
) -> RamEstimate {
    let moe = scan.experts > 0;
    let layers = meta.layers;
    let ctx = if meta.ctx > 0 { meta.ctx } else { 4096 };
    let mut kv_w = scan.kv_width;
    if kv_w == 0 {
        kv_w = (meta.embed / 4).max(1); // rough GQA fallback
    }
    let elem: f64 = match kv_q {
        "q8_0" => 1.0,
        "q4_0" => 0.5,
        _ => 2.0,
    };
    let kv = if layers > 0 {
        (2.0 * layers as f64 * ctx as f64 * kv_w as f64 * elem) as u64
    } else {
        0
    };
    let total = if scan.tensor_bytes > 0 { scan.tensor_bytes } else { file_size };
    let expert = scan.expert_bytes;
    let mut out = RamEstimate {
        moe,
        experts: scan.experts,
        experts_used: scan.experts_used,
        kv,
        resident: 0,
        full: 0,
        tok_bytes: 0,
        tok_lo: 0.0,
        tok_hi: 0.0,
    };
    if moe {
        let rest = if expert > 0 {
            total.saturating_sub(expert)
        } else {
            (total as f64 * 0.2) as u64
        };
        let act = if expert > 0 && scan.experts_used > 0 {
            expert as f64 * (scan.experts_used as f64 / scan.experts as f64)
        } else {
            expert as f64 * 0.1
        };
        out.resident = (rest as f64 * 1.12 + kv as f64 + 0.4 * (1 << 30) as f64) as u64;
        out.tok_bytes = (act + kv as f64 / ctx as f64) as u64;
    } else {
        out.resident = (file_size as f64 * 1.12 + kv as f64) as u64;
        out.tok_bytes = file_size;
    }
    out.full = (file_size as f64 * 1.12 + kv as f64) as u64;
    let mb = (out.tok_bytes as f64 / (1 << 20) as f64).max(1.0);
    out.tok_lo = (2500.0 / mb * 10.0).round() / 10.0;
    out.tok_hi = (6000.0 / mb * 10.0).round() / 10.0;
    out
}

// ─── llama-server flag builders ──────────────────────────────────────────────

pub const LLM_OPT_FLAGS: [&str; 8] = [
    "-fa", "--cache-type-k", "--cache-type-v", "--override-tensor", "-md",
    "--draft-max", "--draft-min", "--draft-p-min",
];

/// Drop optional flags (and their value arguments) from a llama-server
/// command line; `-fa` takes no value.
pub fn strip_optional_flags(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
            continue;
        }
        if LLM_OPT_FLAGS.contains(&a.as_str()) {
            skip = a != "-fa";
            continue;
        }
        out.push(a.clone());
    }
    out
}

/// llama-server arguments for Low-RAM mode + speculative decoding.
pub fn lowram_flags(lowram: bool, kv_q: &str, moe: bool, draft: &str) -> Vec<String> {
    let mut flags = Vec::new();
    let draft_path = Path::new(draft);
    if !draft.trim().is_empty() && draft_path.is_file() {
        flags.push("-md".into());
        flags.push(draft.into());
        flags.push("--draft-max".into());
        flags.push("16".into());
        flags.push("--draft-min".into());
        flags.push("3".into());
    }
    if lowram {
        flags.push("--no-mlock".into());
        flags.push("--no-warmup".into());
        flags.push("-b".into());
        flags.push("128".into());
        flags.push("-ub".into());
        flags.push("128".into());
        if kv_q == "q8_0" || kv_q == "q4_0" {
            flags.push("-fa".into());
            flags.push("--cache-type-k".into());
            flags.push(kv_q.into());
            flags.push("--cache-type-v".into());
            flags.push(kv_q.into());
        }
        if moe {
            flags.push("--override-tensor".into());
            flags.push("exps=CPU".into());
        }
    }
    flags
}

// ─── Chat request body + SSE stream ──────────────────────────────────────────

pub fn chat_body(
    messages: &[Value],
    max_tokens: u64,
    temperature: f64,
    top_p: f64,
    repeat_penalty: f64,
    disable_thinking: bool,
) -> Value {
    let mut body = json!({
        "messages": messages,
        "stream": true,
        "max_tokens": max_tokens,
        "temperature": temperature,
        "top_p": top_p,
    });
    if repeat_penalty > 1.0 {
        body["repeat_penalty"] = json!(repeat_penalty);
    }
    if disable_thinking {
        body["chat_template_kwargs"] = json!({"enable_thinking": false});
    }
    body
}

/// `GET /health` readiness: Ok when serving, "loading" on 503, else the reason.
pub async fn server_ready(client: &reqwest::Client, base_url: &str) -> Result<(), String> {
    let url = format!("{}/health", base_url.trim_end_matches('/'));
    let resp = client.get(&url).send().await.map_err(|e| {
        if e.is_timeout() {
            "timeout".to_string()
        } else {
            e.to_string()
        }
    })?;
    match resp.status().as_u16() {
        200 => Ok(()),
        503 => Err("loading".into()),
        code => Err(format!("HTTP {code}")),
    }
}

/// Accumulated chat statistics.
#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct ChatStats {
    pub answer: String,
    pub reasoning: String,
    pub tokens: u64,
    pub stopped: bool,
}

/// Stream a chat from an OpenAI-compatible server, feeding each visible
/// piece to `on_piece`. Reasoning deltas are collected separately; when
/// `show_thinking` is false they are dropped and `<think>` blocks in the
/// answer text pass through `ThinkFilter`.
pub async fn chat_stream<F: FnMut(&str) + Send>(
    client: &reqwest::Client,
    base_url: &str,
    messages: &[Value],
    max_tokens: u64,
    temperature: f64,
    top_p: f64,
    repeat_penalty: f64,
    show_thinking: bool,
    stop: &AtomicBool,
    mut on_piece: F,
) -> Result<ChatStats, String> {
    let url = format!("{}/v1/chat/completions", base_url.trim_end_matches('/'));
    let body = chat_body(messages, max_tokens, temperature, top_p, repeat_penalty, !show_thinking);
    let resp = client
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream")
        .body(body.to_string())
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    if status >= 400 {
        let text = resp.text().await.unwrap_or_default();
        let msg = serde_json::from_str::<Value>(&text).ok()
            .and_then(|v| v.pointer("/error/message").and_then(|m| m.as_str()).map(String::from))
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(msg);
    }
    let mut stats = ChatStats::default();
    let mut shown_reason = false;
    let mut filter = ThinkFilter::new();
    let mut buffer = String::new();
    let mut stream = resp.bytes_stream();
    use futures_util::StreamExt;
    while let Some(chunk) = stream.next().await {
        if stop.load(Ordering::Relaxed) {
            stats.stopped = true;
            break;
        }
        let bytes = chunk.map_err(|e| e.to_string())?;
        buffer.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(pos) = buffer.find('\n') {
            let line = buffer[..pos].trim().to_string();
            buffer.drain(..pos + 1);
            if !line.starts_with("data:") {
                continue;
            }
            let payload = line[5..].trim();
            if payload == "[DONE]" {
                return Ok(stats);
            }
            let Ok(obj) = serde_json::from_str::<Value>(payload) else { continue };
            let delta = obj.pointer("/choices/0/delta").cloned().unwrap_or(Value::Null);
            let reasoning = delta.get("reasoning_content").and_then(|v| v.as_str()).unwrap_or("");
            let piece = delta.get("content").and_then(|v| v.as_str()).unwrap_or("");
            if reasoning.is_empty() && piece.is_empty() {
                continue;
            }
            stats.tokens += 1;
            if show_thinking {
                if !reasoning.is_empty() {
                    if !shown_reason {
                        on_piece("🧠 ");
                        shown_reason = true;
                    }
                    stats.reasoning.push_str(reasoning);
                    on_piece(reasoning);
                } else {
                    if shown_reason {
                        on_piece("\n\n");
                        shown_reason = false;
                    }
                    stats.answer.push_str(piece);
                    on_piece(piece);
                }
            } else {
                if !reasoning.is_empty() {
                    continue;
                }
                let visible = filter.feed(piece);
                if !visible.is_empty() {
                    stats.answer.push_str(&visible);
                    on_piece(&visible);
                }
            }
        }
    }
    if !show_thinking {
        let tail = filter.flush();
        if !tail.is_empty() {
            stats.answer.push_str(&tail);
            on_piece(&tail);
        }
    }
    Ok(stats)
}

// ─── Think filter: streaming <think>…</think> suppression ────────────────────

const THINK_OPEN: [&str; 3] = ["<think>", "<thinking>", "<reasoning>"];
const THINK_CLOSE: [&str; 3] = ["</think>", "</thinking>", "</reasoning>"];

fn earliest_tag(buf: &str, tags: &[&str]) -> (i64, usize) {
    let mut best = -1i64;
    let mut blen = 0usize;
    for tag in tags {
        if let Some(i) = buf.find(tag) {
            if best == -1 || (i as i64) < best {
                best = i as i64;
                blen = tag.len();
            }
        }
    }
    (best, blen)
}

/// Streaming filter that hides `<think>…</think>` blocks (and their
/// variants) from pieces that may be cut mid-tag.
#[derive(Default)]
pub struct ThinkFilter {
    buf: String,
    inside: bool,
    pub suppressed_chars: usize,
}

impl ThinkFilter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn suppressing(&self) -> bool {
        self.inside
    }

    pub fn feed(&mut self, piece: &str) -> String {
        self.buf.push_str(piece);
        let mut out = String::new();
        loop {
            if self.inside {
                let (pos, len) = earliest_tag(&self.buf, &THINK_CLOSE);
                if pos == -1 {
                    // keep a tail in case a close tag is split across pieces
                    let keep = THINK_CLOSE.iter().map(|t| t.len()).max().unwrap_or(0).saturating_sub(1);
                    if self.buf.len() > keep {
                        let cut = self.buf.len() - keep;
                        self.suppressed_chars += cut;
                        self.buf.drain(..cut);
                    }
                    return out;
                }
                self.suppressed_chars += pos as usize;
                self.buf.drain(..(pos as usize + len));
                self.inside = false;
            } else {
                let (pos, len) = earliest_tag(&self.buf, &THINK_OPEN);
                if pos == -1 {
                    let keep = THINK_OPEN.iter().map(|t| t.len()).max().unwrap_or(0).saturating_sub(1);
                    if self.buf.len() > keep {
                        let cut = self.buf.len() - keep;
                        out.push_str(&self.buf[..cut]);
                        self.buf.drain(..cut);
                    }
                    return out;
                }
                out.push_str(&self.buf[..pos as usize]);
                self.buf.drain(..(pos as usize + len));
                self.inside = true;
            }
        }
    }

    pub fn flush(&mut self) -> String {
        let rest = std::mem::take(&mut self.buf);
        if self.inside {
            self.suppressed_chars += rest.chars().count();
            String::new()
        } else {
            rest
        }
    }
}

// ─── Agent tool belt ─────────────────────────────────────────────────────────

pub const AGENT_READ_BYTES: usize = 5800;

/// Parse the first `<tool_call>{...}</tool_call>` block from model text.
/// Returns (name, args, error, call_text) — error is empty on success.
pub fn parse_tool_call(text: &str) -> Option<(String, Value, String, String)> {
    let open = text.find("<tool_call>")?;
    let after_open = open + "<tool_call>".len();
    let close = text[after_open..].find("</tool_call>")? + after_open;
    let call_text = text[..close + "</tool_call>".len()].to_string();
    let mut raw = text[after_open..close].trim().to_string();
    if let Some(rest) = raw.strip_prefix("```json") {
        raw = rest.trim_start().to_string();
    } else if let Some(rest) = raw.strip_prefix("```") {
        raw = rest.trim_start().to_string();
    }
    if let Some(rest) = raw.strip_suffix("```") {
        raw = rest.trim_end().to_string();
    }
    let parse = |s: &str| serde_json::from_str::<Value>(s).ok();
    let obj = parse(&raw).or_else(|| {
        let i = raw.find('{');
        let j = raw.rfind('}');
        if let (Some(i), Some(j)) = (i, j) {
            if i < j {
                return parse(&raw[i..=j]);
            }
        }
        None
    });
    let Some(obj) = obj else {
        return Some((String::new(), Value::Null,
            "the block must contain valid JSON like {\"name\": ..., \"arguments\": {...}}".into(),
            call_text));
    };
    if !obj.is_object() {
        return Some((String::new(), Value::Null,
            "the block must contain valid JSON like {\"name\": ..., \"arguments\": {...}}".into(),
            call_text));
    }
    let name = obj.get("name").or_else(|| obj.get("tool"))
        .and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let args = obj.get("arguments").or_else(|| obj.get("args"))
        .or_else(|| obj.get("parameters")).cloned().unwrap_or(json!({}));
    let args = if let Some(s) = args.as_str() {
        serde_json::from_str::<Value>(s).unwrap_or(json!({}))
    } else if args.is_object() {
        args
    } else {
        json!({})
    };
    Some((name, args, String::new(), call_text))
}

/// Sensitive locations the agent never touches, even with user consent:
/// `.ssh`, `.gnupg`, `.aws`, `.kube` and the app's own secrets.
pub fn path_blocked(path: &str, protected: &[PathBuf]) -> Result<(), String> {
    let expanded = shellexpand(path);
    let canonical = std::fs::canonicalize(&expanded).unwrap_or(PathBuf::from(&expanded));
    let parts: Vec<String> = canonical.components()
        .filter_map(|c| c.as_os_str().to_str())
        .map(|s| s.to_lowercase())
        .collect();
    for bad in [".ssh", ".gnupg", ".aws", ".kube"] {
        if parts.iter().any(|p| p == bad) {
            return Err(format!("blocked: sensitive location ({bad})"));
        }
    }
    for prot in protected {
        let prot_canon = std::fs::canonicalize(prot).unwrap_or_else(|_| prot.clone());
        if canonical.starts_with(&prot_canon) {
            return Err("blocked: app secrets (API keys / encrypted vaults)".into());
        }
    }
    Ok(())
}

/// Minimal `~` expansion (no full shell word-expansion dependency).
pub fn shellexpand(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    if path == "~" {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home);
        }
    }
    PathBuf::from(path)
}

/// Read a ~5800-byte chunk of a text file from `offset`, with the original's
/// bracket header telling the model where to continue reading.
pub fn agent_read_file(path: &str, offset: u64, protected: &[PathBuf]) -> Result<String, String> {
    path_blocked(path, protected)?;
    let fp = shellexpand(path);
    if !fp.is_file() {
        return Err(format!("not a file: {path}"));
    }
    let size = std::fs::metadata(&fp).map_err(|e| e.to_string())?.len();
    let offset = offset.min(size);
    let mut file = std::fs::File::open(&fp).map_err(|e| e.to_string())?;
    file.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
    let mut data = vec![0u8; AGENT_READ_BYTES];
    let mut read = 0usize;
    loop {
        let n = file.read(&mut data[read..]).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        read += n;
        if read == data.len() {
            break;
        }
    }
    data.truncate(read);
    if offset == 0 && data[..read.min(4096)].contains(&0) {
        return Ok(format!("[binary file, {size} bytes — not shown]"));
    }
    let end = offset + read as u64;
    let tail = if end < size {
        format!("; more remains — call read_file with offset={end}, or analyze_file for the whole file]")
    } else {
        "; end of file]".to_string()
    };
    let text = String::from_utf8_lossy(&data).into_owned();
    let commas = |n: u64| crate::api_tools::fmt_commas(n as f64, 0);
    Ok(format!("[bytes {}-{} of {}{tail}\n{text}",
        commas(offset), commas(end), commas(size)))
}

/// Write (or append to) a file — 1 MB cap, parent folder must exist.
pub fn agent_write_file(
    path: &str,
    content: &str,
    append: bool,
    protected: &[PathBuf],
) -> Result<String, String> {
    path_blocked(path, protected)?;
    if content.len() > 1_000_000 {
        return Err("content too large (max 1 MB)".into());
    }
    let fp = shellexpand(path);
    if let Some(parent) = fp.parent() {
        if !parent.is_dir() {
            return Err("parent folder does not exist".into());
        }
    }
    let bytes = content.as_bytes();
    if append {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().append(true).create(true)
            .open(&fp).map_err(|e| e.to_string())?;
        f.write_all(bytes).map_err(|e| e.to_string())?;
    } else {
        std::fs::write(&fp, bytes).map_err(|e| e.to_string())?;
    }
    Ok(format!("{} {} bytes to {}",
        if append { "appended" } else { "wrote" },
        bytes.len(),
        std::fs::canonicalize(&fp).unwrap_or(fp).display()))
}

/// List a directory (dirs first), 200 entries max.
pub fn agent_list_dir(path: &str, protected: &[PathBuf]) -> Result<String, String> {
    path_blocked(path, protected)?;
    let fp = shellexpand(path);
    if !fp.is_dir() {
        return Err(format!("not a directory: {path}"));
    }
    let mut dirs: Vec<String> = Vec::new();
    let mut files: Vec<(String, u64)> = Vec::new();
    for entry in std::fs::read_dir(&fp).map_err(|e| e.to_string())?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        match entry.file_type() {
            Ok(t) if t.is_dir() => dirs.push(format!("[DIR]  {name}")),
            Ok(_) => {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                files.push((name, size));
            }
            Err(_) => continue,
        }
    }
    dirs.sort();
    files.sort();
    let mut lines: Vec<String> = dirs.clone();
    for (name, size) in files.iter().take(200usize.saturating_sub(dirs.len())) {
        lines.push(format!("{name} ({size} bytes)"));
    }
    if dirs.len() + files.len() > 200 {
        lines.push("…and more (limit 200)".to_string());
    }
    Ok(lines.join("\n"))
}

/// A tiny shell-less command splitter (shlex posix-style).
pub fn split_command(cmd: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut started = false;
    for ch in cmd.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if Some(ch) == quote {
            quote = None;
            continue;
        }
        if quote.is_none() && (ch == '\'' || ch == '"') {
            quote = Some(ch);
            started = true;
            continue;
        }
        if quote.is_none() && ch.is_whitespace() {
            if started {
                out.push(std::mem::take(&mut cur));
                started = false;
            }
            continue;
        }
        cur.push(ch);
        started = true;
    }
    if escaped || quote.is_some() {
        return Err("cannot parse command: unbalanced quotes".into());
    }
    if started {
        out.push(cur);
    }
    if out.is_empty() {
        return Err("empty command".into());
    }
    Ok(out)
}

/// Run a command with no shell, no pipes, and a timeout — returns the
/// original's `[exit code N]\n{output}` report.
pub fn agent_run_command(command: &str, timeout_secs: u64) -> Result<String, String> {
    let cmd = command.trim();
    if cmd.is_empty() {
        return Err("empty command".into());
    }
    let args = split_command(cmd).map_err(|e| format!("cannot parse command: {e}"))?;
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let (code, out) = crate::util::run_cmd(&refs, timeout_secs);
    Ok(format!("[exit code {code}]\n{}", out.trim()))
}

/// HTML → readable text (no scripts/styles), like the original's converter.
pub fn agent_html_to_text(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut rest = src.to_string();
    // Strip script/style/noscript/svg/head blocks.
    for tag in ["script", "style", "noscript", "svg", "head"] {
        let open = format!("<{tag}");
        let close = format!("</{tag}>");
        let mut cleaned = String::with_capacity(rest.len());
        let mut cursor = rest.as_str();
        while let Some(i) = cursor.to_lowercase().find(&open) {
            let after = &cursor[i..];
            match after.to_lowercase().find(&close) {
                Some(j) => {
                    cleaned.push_str(&cursor[..i]);
                    cleaned.push(' ');
                    cursor = &after[j + close.len()..];
                }
                None => break,
            }
        }
        cleaned.push_str(cursor);
        rest = cleaned;
    }
    // Block tags become newlines, other tags vanish.
    let block_tags = ["</p>", "</div>", "</li>", "</tr>", "</h1>", "</h2>", "</h3>",
        "</h4>", "</h5>", "</h6>", "</section>", "</article>", "</ul>", "</ol>",
        "</table>", "<br>", "<br/>", "<br />"];
    let mut in_tag = false;
    for ch in rest.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    for tag in block_tags {
        out = out.replace(tag, "\n");
    }
    let text = html_unescape(&out);
    // Squeeze whitespace runs (keep newlines).
    let mut squeezed = String::with_capacity(text.len());
    let mut prev_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() && ch != '\n' {
            if !prev_space {
                squeezed.push(' ');
            }
            prev_space = true;
        } else {
            squeezed.push(ch);
            prev_space = ch == '\n';
        }
    }
    squeezed.trim().to_string()
}

async fn agent_fetch_url(client: &reqwest::Client, url: &str, max_bytes: usize) -> Result<(u16, String, String), String> {
    let lowered = url.to_lowercase();
    if !lowered.starts_with("http://") && !lowered.starts_with("https://") {
        return Err("only http:// and https:// URLs are allowed".into());
    }
    let resp = client.get(url)
        .header("User-Agent", "Mozilla/5.0 (compatible; Ultimate Toolbox)")
        .header("Accept", "text/html,application/json,text/plain;q=0.9,*/*;q=0.5")
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let code = resp.status().as_u16();
    let ct = resp.headers().get("content-type")
        .and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let low_ct = ct.to_lowercase();
    if low_ct.starts_with("image/") || low_ct.starts_with("audio/")
        || low_ct.starts_with("video/") || low_ct.contains("pdf")
        || low_ct.contains("zip") || low_ct.contains("octet-stream") {
        return Ok((code, ct, String::new()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(max_bytes)]).into_owned();
    Ok((code, ct, text))
}

/// Route a hard-coded endpoint through api_tools' host override (tests).
fn api_tools_url_for(default: &str) -> String {
    crate::api_tools::url_for_public(default)
}

/// Search: DuckDuckGo HTML first, Wikipedia API as the fallback — no keys.
pub async fn agent_web_search(client: &reqwest::Client, query: &str, n: usize) -> Result<String, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("empty query".into());
    }
    let mut items: Vec<(String, String, String)> = Vec::new();
    let mut source = "DuckDuckGo";
    if let Ok((200, _, body)) = agent_fetch_url(client,
        &api_tools_url_for(&format!("https://html.duckduckgo.com/html/?q={}", urlencoding::encode(q))), 1_500_000)
        .await
    {
        let (links, snippets) = extract_ddg_results(&body, n);
        for (k, (title, href)) in links.into_iter().enumerate() {
            items.push((title, href, snippets.get(k).cloned().unwrap_or_default()));
        }
    }
    if items.is_empty() {
        source = "Wikipedia";
        let d = http_json(client,
            &api_tools_url_for(&format!("https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch={}&format=json&srlimit={}",
                urlencoding::encode(q), n)), &[]).await?;
        if let Some(rows) = d.pointer("/query/search").and_then(|v| v.as_array()) {
            for r in rows.iter().take(n) {
                let title = r.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let href = format!("https://en.wikipedia.org/wiki/{}",
                    urlencoding::encode(&title.replace(' ', "_")));
                let snippet = agent_html_to_text(r.get("snippet").and_then(|v| v.as_str()).unwrap_or(""));
                items.push((title, href, snippet));
            }
        }
    }
    if items.is_empty() {
        return Ok("no results".into());
    }
    let mut lines = vec![format!("Search results for \u{201c}{q}\u{201d} ({source}):"), String::new()];
    for (i, (title, href, snippet)) in items.iter().enumerate() {
        lines.push(format!("{}. {}\n   {href}\n   {snippet}", i + 1, title));
    }
    Ok(lines.join("\n"))
}

/// Extract DuckDuckGo result links (`result__a` anchors, `uddg` param
/// unwrapped) plus their `result__snippet` texts, paired by index.
pub fn extract_ddg_results(body: &str, n: usize) -> (Vec<(String, String)>, Vec<String>) {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut snippets: Vec<String> = Vec::new();
    let mut cursor = body;
    while out.len() < n {
        let Some(attrs_start) = find_anchor_with(cursor, "result__a") else { break };
        let after_attrs = &cursor[attrs_start.1..];
        let Some(close) = after_attrs.find("</a>") else { break };
        let inner = &after_attrs[..close];
        let href = extract_attr(&cursor[attrs_start.0..attrs_start.1], "href").unwrap_or_default();
        let mut href = html_unescape(&href);
        if let Some(rest) = href.strip_prefix("//") {
            href = format!("https://{rest}");
        }
        if let Some(qs_pos) = href.find('?') {
            let qs = href[qs_pos + 1..].to_string();
            for pair in qs.split('&') {
                if let Some(value) = pair.strip_prefix("uddg=") {
                    href = urlencoding::decode(value).map(|s| s.into_owned()).unwrap_or(value.to_string());
                }
            }
        }
        out.push((agent_html_to_text(inner), href));
        cursor = &after_attrs[close + 4..];
    }
    // Snippets come in document order; pair them by index like the original.
    let mut sn_cursor = body;
    while snippets.len() < out.len() {
        let Some(found) = find_anchor_with(sn_cursor, "result__snippet") else { break };
        let after_attrs = &sn_cursor[found.1..];
        let Some(close) = after_attrs.find("</a>") else { break };
        snippets.push(agent_html_to_text(&after_attrs[..close]));
        sn_cursor = &after_attrs[close + 4..];
    }
    (out, snippets)
}

/// Find the next `<a …result__a…>` anchor: returns (attrs_start, tag_end).
fn find_anchor_with(html: &str, marker: &str) -> Option<(usize, usize)> {
    let mut cursor = 0usize;
    while let Some(i) = html[cursor..].find("<a") {
        let start = cursor + i;
        let tag_end = html[start..].find('>')? + start;
        let attrs = &html[start..tag_end];
        if attrs.contains(marker) {
            return Some((start, tag_end + 1));
        }
        cursor = tag_end + 1;
    }
    None
}

fn extract_attr(attrs: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let i = attrs.find(&needle)? + needle.len();
    let rest = &attrs[i..];
    let j = rest.find('"')?;
    Some(rest[..j].to_string())
}

/// Fetch a page for the agent: content-type guard, size cap, HTML → text.
pub async fn agent_web_fetch(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let (code, ct, text) = agent_fetch_url(client, url, 1_500_000).await?;
    if code >= 400 {
        return Err(format!("HTTP {code}"));
    }
    let low_ct = ct.to_lowercase();
    if text.is_empty() {
        return Ok(format!("[{code}] {ct} — binary content not shown"));
    }
    let body = if low_ct.contains("html") { agent_html_to_text(&text) } else { text };
    let max_chars = 6000;
    let mut out = body.chars().take(max_chars).collect::<String>();
    if body.chars().count() > max_chars {
        out.push_str(&format!("\n[truncated — {}/{} chars]", max_chars, body.chars().count()));
    }
    Ok(format!("[{code}] {ct}\n{out}"))
}

// ─── llama-server auto-start ─────────────────────────────────────────────────

/// Start `llama-server` with the model + flags, poll /health until ready
/// (up to `ready_timeout` seconds), return the base URL.
pub async fn auto_start_server(
    binary: &str,
    model: &str,
    ctx: u64,
    gpu_layers: u64,
    threads: u64,
    port: u64,
    extra_flags: &[String],
    ready_timeout: std::time::Duration,
    stop: &AtomicBool,
) -> Result<String, String> {
    let port = port.max(1024);
    let base = format!("http://127.0.0.1:{port}");
    let mut cmd = tokio::process::Command::new(binary);
    cmd.args(["-m", model, "-c", &ctx.to_string(), "-ngl", &gpu_layers.to_string(),
        "-t", &threads.to_string(), "--port", &port.to_string()]);
    cmd.args(extra_flags);
    cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("Failed to start llama-server: {e}"))?;
    let client = crate::net_tools::build_client();
    let deadline = tokio::time::Instant::now() + ready_timeout;
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill().await;
            return Err("cancelled".into());
        }
        match server_ready(&client, &base).await {
            Ok(()) => return Ok(base),
            Err(reason) if reason == "loading" => {}
            Err(_) => {}
        }
        if tokio::time::Instant::now() >= deadline {
            let _ = child.kill().await;
            return Err("server did not become ready in time".into());
        }
        // If the process died, bail out instead of waiting for the deadline.
        if let Ok(Some(_)) = child.try_wait() {
            return Err("Failed to start llama-server".into());
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
}

/// Scan cache keyed by path+mtime+size (the original keeps 8 entries).
pub struct ScanCache(Mutex<HashMap<String, TensorScan>>);

impl ScanCache {
    pub fn new() -> Self {
        Self(Mutex::new(HashMap::new()))
    }

    pub fn get(&self, path: &Path) -> TensorScan {
        let key = Self::key(path);
        if let Ok(map) = self.0.lock() {
            if let Some(hit) = map.get(&key) {
                return hit.clone();
            }
        }
        let scan = scan_gguf_tensors(path);
        if let Ok(mut map) = self.0.lock() {
            if map.len() > 8 {
                map.clear();
            }
            map.insert(key, scan.clone());
        }
        scan
    }

    fn key(path: &Path) -> String {
        let meta = std::fs::metadata(path).ok();
        let mtime = meta.as_ref().and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos()).unwrap_or(0);
        format!("{}:{}:{}", path.display(), mtime, meta.map(|m| m.len()).unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gguf_metadata_reads_a_handcrafted_header() {
        let path = std::env::temp_dir().join("probe_gguf_meta.gguf");
        std::fs::write(&path, build_gguf_fixture(true)).unwrap();
        let meta = read_gguf_metadata(&path);
        assert_eq!(meta.name, "TestModel");
        assert_eq!(meta.arch, "qwen3moe");
        assert_eq!(meta.quant, "Q4_K_M");
        assert_eq!(meta.ctx, 32768);
        assert_eq!(meta.layers, 48);
        assert_eq!(meta.embed, 1024);
        assert_eq!(meta.vocab, 151936);
        assert_eq!(meta.size_label, "30B");
        let _ = std::fs::remove_file(&path);
        // A non-GGUF file yields an empty struct.
        let junk = std::env::temp_dir().join("probe_not_gguf.gguf");
        std::fs::write(&junk, b"not a model").unwrap();
        assert!(read_gguf_metadata(&junk).name.is_empty());
        let _ = std::fs::remove_file(&junk);
    }

    #[test]
    fn tensor_scan_finds_experts_and_kv_width() {
        let path = std::env::temp_dir().join("probe_gguf_scan.gguf");
        std::fs::write(&path, build_gguf_fixture(true)).unwrap();
        let scan = scan_gguf_tensors(&path);
        assert_eq!(scan.experts, 128);
        assert_eq!(scan.experts_used, 8);
        assert_eq!(scan.kv_heads, 4);
        assert_eq!(scan.key_length, 128);
        assert_eq!(scan.kv_width, 512);
        // tensor_bytes: 1-d F32 tensor of 100 elems = 400 bytes, plus the
        // 3-d .ffn_ F16 tensor 2×3×4 = 24 elems → 48 bytes.
        assert_eq!(scan.tensor_bytes, 400 + 48);
        assert_eq!(scan.expert_bytes, 48);
        // Cache returns the same numbers.
        let cache = ScanCache::new();
        assert_eq!(cache.get(&path).tensor_bytes, 448);
        let _ = std::fs::remove_file(&path);
        // Garbage → empty scan.
        let junk = std::env::temp_dir().join("probe_scan_junk.gguf");
        std::fs::write(&junk, b"GG\xff").unwrap();
        assert_eq!(scan_gguf_tensors(&junk).tensor_bytes, 0);
        let _ = std::fs::remove_file(&junk);
    }

    /// A minimal GGUF v2 file: header + kv pairs + tensor entries.
    /// `with_experts` adds the architecture keys the scan looks for.
    fn build_gguf_fixture(with_experts: bool) -> Vec<u8> {
        fn str_val(s: &str) -> Vec<u8> {
            let mut v: Vec<u8> = Vec::new();
            v.extend_from_slice(&8u32.to_le_bytes());
            v.extend_from_slice(&(s.len() as u64).to_le_bytes());
            v.extend_from_slice(s.as_bytes());
            v
        }
        fn u64_val(n: u64) -> Vec<u8> {
            let mut v: Vec<u8> = Vec::new();
            v.extend_from_slice(&10u32.to_le_bytes());
            v.extend_from_slice(&n.to_le_bytes());
            v
        }
        let mut pairs: Vec<(String, Vec<u8>)> = Vec::new();
        pairs.push(("general.name".into(), str_val("TestModel")));
        pairs.push(("general.architecture".into(), str_val("qwen3moe")));
        pairs.push(("general.file_type".into(), u64_val(15))); // Q4_K_M
        pairs.push(("qwen3moe.context_length".into(), u64_val(32768)));
        pairs.push(("qwen3moe.block_count".into(), u64_val(48)));
        pairs.push(("qwen3moe.embedding_length".into(), u64_val(1024)));
        pairs.push(("qwen3moe.vocab_size".into(), u64_val(151936)));
        if with_experts {
            pairs.push(("general.size_label".into(), str_val("30B")));
            pairs.push(("qwen3moe.expert_count".into(), u64_val(128)));
            pairs.push(("qwen3moe.expert_used_count".into(), u64_val(8)));
            pairs.push(("qwen3moe.attention.head_count_kv".into(), u64_val(4)));
            pairs.push(("qwen3moe.attention.key_length".into(), u64_val(128)));
        }
        let mut buf: Vec<u8> = Vec::new();
        buf.extend_from_slice(b"GGUF");
        buf.extend_from_slice(&2u32.to_le_bytes()); // version
        buf.extend_from_slice(&2u64.to_le_bytes()); // tensor count
        buf.extend_from_slice(&(pairs.len() as u64).to_le_bytes()); // kv_count
        for (key, value) in &pairs {
            buf.extend_from_slice(&(key.len() as u64).to_le_bytes());
            buf.extend_from_slice(key.as_bytes());
            buf.extend_from_slice(value);
        }
        // Tensor 1: "blk.0.attn_q" — 1-d, 100 elems, F32 (type 0) → 400 bytes.
        let mut tensor = |name: &str, dims: &[u64], ttype: u32| {
            buf.extend_from_slice(&(name.len() as u64).to_le_bytes());
            buf.extend_from_slice(name.as_bytes());
            buf.extend_from_slice(&(dims.len() as u32).to_le_bytes());
            for d in dims {
                buf.extend_from_slice(&d.to_le_bytes());
            }
            buf.extend_from_slice(&ttype.to_le_bytes());
            buf.extend_from_slice(&0u64.to_le_bytes()); // offset
        };
        tensor("blk.0.attn_q", &[100], 0);
        // Tensor 2: "blk.0.ffn_gate_exps" — 3-d, 2×3×4 elems, F16 (type 1) → 48 bytes.
        tensor("blk.0.ffn_gate_exps", &[2, 3, 4], 1);
        buf
    }

    #[test]
    fn estimate_ram_matches_the_formulas() {
        let meta = GgufMeta { layers: 48, ctx: 32768, embed: 1024, ..Default::default() };
        let scan = TensorScan {
            experts: 128, experts_used: 8,
            kv_heads: 4, key_length: 128, kv_width: 512,
            tensor_bytes: 30_000_000_000, expert_bytes: 24_000_000_000,
            ..Default::default()
        };
        let est = estimate_ram(&meta, &scan, 20_000_000_000, false, "f16");
        assert!(est.moe);
        // kv = 2 × 48 × 32768 × 512 × 2 bytes
        assert_eq!(est.kv, 2 * 48 * 32768 * 512 * 2);
        // resident = int(rest × 1.12 + kv + 0.4 GiB) — one truncating cast
        let rest = 30_000_000_000u64 - 24_000_000_000u64;
        assert_eq!(est.resident,
            (rest as f64 * 1.12 + est.kv as f64 + 0.4 * (1 << 30) as f64) as u64);
        // full = int(file_size × 1.12 + kv)
        assert_eq!(est.full, (20_000_000_000.0 * 1.12 + est.kv as f64) as u64);
        // tok/s range on 2500–6000 MB/s drives
        let mb = (est.tok_bytes as f64 / (1 << 20) as f64).max(1.0);
        assert!((est.tok_lo - (2500.0 / mb * 10.0).round() / 10.0).abs() < 1e-9);
        assert!(est.tok_hi > est.tok_lo);
        // Dense model: resident == full, tok_bytes = file_size.
        let dense_scan = TensorScan::default();
        let est = estimate_ram(&meta, &dense_scan, 8_000_000_000, false, "f16");
        assert!(!est.moe);
        assert_eq!(est.resident, est.full);
        assert_eq!(est.tok_bytes, 8_000_000_000);
    }

    #[test]
    fn server_flags_build_and_strip() {
        assert!(lowram_flags(false, "f16", false, "").is_empty());
        let draft = std::env::temp_dir().join("probe_draft.gguf");
        let draft = draft.to_str().unwrap().to_string();
        std::fs::write(&draft, b"x").unwrap();
        let flags = lowram_flags(true, "q8_0", true, &draft);
        assert!(flags.contains(&"-md".to_string()) && flags.contains(&draft.clone()));
        assert!(flags.contains(&"--no-mlock".to_string()));
        assert!(flags.contains(&"--no-warmup".to_string()));
        assert!(flags.contains(&"--override-tensor".to_string()));
        assert_eq!(flags.iter().filter(|f| *f == "128").count(), 2, "-b/-ub 128");
        let stripped = strip_optional_flags(&flags);
        assert!(!stripped.contains(&"-fa".to_string()), "-fa removed");
        assert!(!stripped.contains(&"--cache-type-k".to_string()));
        assert!(stripped.contains(&"--no-mlock".to_string()), "mandatory kept");
        assert!(!stripped.contains(&"--override-tensor".to_string()),
            "optional flags and their values are stripped for local loads");
        assert!(!stripped.contains(&"exps=CPU".to_string()));
        assert!(!lowram_flags(true, "q8_0", false, "/missing.gguf").contains(&"-md".to_string()),
            "missing draft model ignored");
        let _ = std::fs::remove_file(&draft);
    }

    #[test]
    fn chat_body_shapes_the_request() {
        let msgs = vec![json!({"role": "user", "content": "hi"})];
        let body = chat_body(&msgs, 512, 0.7, 0.9, 1.1, true);
        assert_eq!(body["stream"], json!(true));
        assert_eq!(body["max_tokens"], json!(512));
        assert_eq!(body["temperature"], json!(0.7));
        assert_eq!(body["top_p"], json!(0.9));
        assert_eq!(body["repeat_penalty"], json!(1.1));
        assert_eq!(body["chat_template_kwargs"]["enable_thinking"], json!(false));
        // repeat_penalty ≤ 1 is omitted; thinking stays enabled.
        let body = chat_body(&msgs, 256, 0.7, 0.9, 1.0, false);
        assert!(body.get("repeat_penalty").is_none());
        assert!(body.get("chat_template_kwargs").is_none());
    }

    #[test]
    fn think_filter_suppresses_split_blocks() {
        let mut f = ThinkFilter::new();
        let mut out = String::new();
        for piece in ["Hel", "lo <thi", "nk>hidden st", "uff</thi", "nk> world"] {
            out.push_str(&f.feed(piece));
        }
        out.push_str(&f.flush());
        assert_eq!(out, "Hello  world", "block hidden, text kept: {out:?}");
        assert!(f.suppressed_chars > 0);
        assert!(!f.suppressing());

        let mut f = ThinkFilter::new();
        let mut out = f.feed("<reasoning>abc");
        out.push_str(&f.feed("</reasoning>def"));
        out.push_str(&f.flush());
        assert_eq!(out, "def");

        // No tags at all → passthrough.
        let mut f = ThinkFilter::new();
        let mut out = f.feed("plain ");
        out.push_str(&f.feed("text"));
        out.push_str(&f.flush());
        assert_eq!(out, "plain text");
    }

    #[test]
    fn tool_call_parsing_recovers_from_fences() {
        let (name, args, err, call) = parse_tool_call(
            "Sure!\n<tool_call>{\"name\": \"web_search\", \"arguments\": {\"query\": \"rust\"}}</tool_call> done")
            .unwrap();
        assert_eq!(name, "web_search");
        assert_eq!(args["query"], "rust");
        assert!(err.is_empty());
        assert!(call.starts_with("Sure!"));
        // Fenced JSON and alternate key spellings.
        let (name, args, err, _) = parse_tool_call(
            "<tool_call>```json\n{\"tool\": \"read_file\", \"args\": {\"path\": \"/a\"}}\n```</tool_call>")
            .unwrap();
        assert_eq!(name, "read_file");
        assert_eq!(args["path"], "/a");
        assert!(err.is_empty());
        // String arguments are parsed.
        let (_, args, _, _) = parse_tool_call(
            "<tool_call>{\"name\": \"x\", \"arguments\": \"{\\\"a\\\": 1}\"}</tool_call>").unwrap();
        assert_eq!(args["a"], 1);
        // Invalid JSON → the original's error message.
        let (_, _, err, _) = parse_tool_call("<tool_call>not json</tool_call>").unwrap();
        assert!(err.contains("must contain valid JSON"));
        // No block at all → None.
        assert!(parse_tool_call("just talking").is_none());
        // Unclosed block → None.
        assert!(parse_tool_call("<tool_call>{\"name\": \"x\"}").is_none());
    }

    #[test]
    fn path_guard_blocks_sensitive_locations() {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/home/z".into());
        let protected = vec![PathBuf::from(&home).join(".ultimate_toolbox")];
        assert!(path_blocked(&format!("{home}/project/file.txt"), &protected).is_ok());
        let err = path_blocked(&format!("{home}/.ssh/id_rsa"), &protected).unwrap_err();
        assert!(err.contains("sensitive location (.ssh)"), "{err}");
        assert!(path_blocked(&format!("{home}/.gnupg/x"), &protected).is_err());
        assert!(path_blocked(&format!("{home}/.aws/creds"), &protected).is_err());
        assert!(path_blocked(&format!("{home}/.kube/config"), &protected).is_err());
        std::fs::create_dir_all(&protected[0]).ok();
        let err = path_blocked(&format!("{}/settings.json", protected[0].display()), &protected).unwrap_err();
        assert!(err.contains("app secrets"), "{err}");
        assert!(path_blocked(&format!("{}/other.txt", protected[0].display()), &protected).is_err());
    }

    #[test]
    fn read_file_chunks_and_detects_binary() {
        let dir = std::env::temp_dir().join("llm_read_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let protected: Vec<PathBuf> = Vec::new();
        let path = dir.join("big.txt");
        let content = "x".repeat(AGENT_READ_BYTES + 200);
        std::fs::write(&path, &content).unwrap();
        let report = agent_read_file(path.to_str().unwrap(), 0, &protected).unwrap();
        assert!(report.starts_with("[bytes 0-5,800 of 6,000"), "{report}");
        assert!(report.contains("more remains — call read_file with offset=5800"));
        let report = agent_read_file(path.to_str().unwrap(), AGENT_READ_BYTES as u64, &protected).unwrap();
        assert!(report.contains("end of file]"), "{report}");
        assert!(report.ends_with(&"x".repeat(200)));
        // Binary content is not shown.
        let bin = dir.join("blob.bin");
        std::fs::write(&bin, [0u8, 1, 2, 3]).unwrap();
        let report = agent_read_file(bin.to_str().unwrap(), 0, &protected).unwrap();
        assert!(report.contains("[binary file, 4 bytes — not shown]"), "{report}");
        // Missing file and blocked paths error out.
        assert!(agent_read_file("/no/such/file", 0, &protected).is_err());
        let home = std::env::var("HOME").unwrap_or_else(|_| "/home/z".into());
        assert!(agent_read_file(&format!("{home}/.ssh/id_rsa"), 0, &protected).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_file_caps_and_appends() {
        let dir = std::env::temp_dir().join("llm_write_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let protected: Vec<PathBuf> = Vec::new();
        let path = dir.join("out.txt");
        let report = agent_write_file(path.to_str().unwrap(), "hello", false, &protected).unwrap();
        assert!(report.starts_with("wrote 5 bytes to"), "{report}");
        let report = agent_write_file(path.to_str().unwrap(), " world", true, &protected).unwrap();
        assert!(report.starts_with("appended 6 bytes to"), "{report}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello world");
        assert!(agent_write_file(path.to_str().unwrap(), &"x".repeat(1_000_001), false, &protected)
            .unwrap_err().contains("content too large"));
        assert!(agent_write_file("/no/parent/f.txt", "x", false, &protected)
            .unwrap_err().contains("parent folder"));
        let home = std::env::var("HOME").unwrap_or_else(|_| "/home/z".into());
        assert!(agent_write_file(&format!("{home}/.aws/x"), "x", false, &protected).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_dir_and_command_splitter() {
        let dir = std::env::temp_dir().join("llm_ls_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "12345").unwrap();
        let out = agent_list_dir(dir.to_str().unwrap(), &[]).unwrap();
        assert!(out.contains("[DIR]  sub"), "{out}");
        assert!(out.contains("a.txt (5 bytes)"), "{out}");
        assert!(agent_list_dir("/no/such/dir", &[]).is_err());

        let args = split_command("run --flag \"two words\" 'sq value' esc\\ ape").unwrap();
        assert_eq!(args, vec!["run", "--flag", "two words", "sq value", "esc ape"]);
        assert!(split_command("unbalanced \"quote").is_err());
        assert!(split_command("   ").unwrap_err().contains("empty"));
        // Real command execution through the guarded runner.
        let out = agent_run_command("echo hello world", 10).unwrap();
        assert!(out.starts_with("[exit code 0]"), "{out}");
        assert!(out.contains("hello world"));
        assert!(agent_run_command("", 10).unwrap_err().contains("empty command"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn html_to_text_strips_tags_and_scripts() {
        let src = "<html><head><style>p{}</style></head><body>\
                   <h1>Title</h1><p>Para <b>bold</b> text.</p><script>alert(1)</script>\
                   <br/>next&amp;more</body></html>";
        let text = agent_html_to_text(src);
        assert!(text.contains("Title"), "{text}");
        assert!(text.contains("Para bold text."), "{text}");
        assert!(text.contains("next&more"), "{text}");
        assert!(!text.contains("alert"), "{text}");
        assert!(!text.contains("<"), "{text}");
    }

    #[test]
    fn ddg_result_extraction_unwraps_uddg() {
        let body = r#"<div>
<a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fa&amp;rut=1">First <b>Result</b></a>
<a class="result__snippet" href="/x">snip</a>
<a rel="nofollow" class="result__a" href="https://direct.example.com/b">Second</a>
</div>"#;
        let (links, snippets) = extract_ddg_results(body, 5);
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].0, "First Result");
        assert_eq!(links[0].1, "https://example.com/a");
        assert_eq!(links[1].1, "https://direct.example.com/b");
        // The result__snippet anchor is paired by index.
        assert_eq!(snippets.len(), 1, "snippet count follows link count");
        assert!(snippets[0].contains("snip"), "{snippets:?}");
        assert!(extract_ddg_results("no anchors here", 5).0.is_empty());
    }

    #[tokio::test]
    async fn web_search_falls_back_to_wikipedia() {
        let _guard = crate::api_tools::with_server();
        let mut server = mockito::Server::new_async().await;
        crate::api_tools::set_host_override(Some(server.url()));
        let ddg = server.mock("GET", "/html/").match_query(mockito::Matcher::Any)
            .with_status(200).with_body("<html>no anchors</html>").create();
        let wiki = server.mock("GET", "/w/api.php").match_query(mockito::Matcher::Any)
            .with_status(200)
            .with_body(r#"{"query":{"search":[{"title":"Rust (programming language)","snippet":"&lt;b&gt;a systems language&lt;/b&gt;"}]}}"#)
            .create();
        let client = reqwest::Client::new();
        let report = agent_web_search(&client, "rust", 6).await.unwrap();
        ddg.assert();
        wiki.assert();
        assert!(report.contains("Search results for \u{201c}rust\u{201d} (Wikipedia):"), "{report}");
        assert!(report.contains("1. Rust (programming language)"), "{report}");
        assert!(report.contains("https://en.wikipedia.org/wiki/Rust_%28programming_language%29"), "{report}");
        assert!(report.contains("<b>a systems language</b>"), "{report}");
        assert!(agent_web_search(&client, "", 6).await.unwrap_err().contains("empty query"));
    }

}
