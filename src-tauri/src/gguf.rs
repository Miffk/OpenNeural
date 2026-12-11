//! Minimal GGUF header reader. Extracts the metadata needed to estimate memory
//! usage (layers, heads, context, experts…) from a local file or from the first
//! bytes of a remote file fetched with an HTTP Range request.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{self, Read};

const MAGIC: &[u8; 4] = b"GGUF";
/// Strings / arrays longer than this are treated as corruption.
const MAX_LEN: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    U64(u64),
    I64(i64),
    F64(f64),
    Bool(bool),
    Str(String),
    /// Arrays are skipped; only their element count is kept (or a numeric array if short).
    Array { len: u64, ints: Vec<i64> },
}

impl Value {
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Value::U64(v) => Some(*v),
            Value::I64(v) if *v >= 0 => Some(*v as u64),
            Value::F64(v) if *v >= 0.0 => Some(*v as u64),
            // Per-layer arrays (e.g. head_count_kv in some models): use the max.
            Value::Array { ints, .. } if !ints.is_empty() => ints.iter().copied().max().map(|v| v.max(0) as u64),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
}

/// Diffusion / video architectures written by city96-style converters.
pub fn is_diffusion_arch(arch: &str) -> bool {
    matches!(
        arch,
        "flux" | "sd1" | "sd3" | "sdxl" | "wan" | "hyvid" | "ltxv" | "aura" | "hidream" | "cosmos" | "lumina2" | "chroma" | "qwen_image" | "z_image" | "ideogram"
    )
}

/// Summary of the fields relevant for the recommender.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GgufMeta {
    pub architecture: Option<String>,
    pub name: Option<String>,
    pub size_label: Option<String>,
    pub block_count: Option<u64>,
    pub context_length: Option<u64>,
    pub embedding_length: Option<u64>,
    pub head_count: Option<u64>,
    pub head_count_kv: Option<u64>,
    pub key_length: Option<u64>,
    pub value_length: Option<u64>,
    pub expert_count: Option<u64>,
    pub expert_used_count: Option<u64>,
    pub file_type: Option<u64>,
    pub tensor_count: u64,
    /// Header was cut short (remote partial read): later keys may be missing.
    pub truncated: bool,
    /// Has `tokenizer.ggml.*` keys: every llama.cpp language model does.
    #[serde(default)]
    pub has_tokenizer: bool,
}

impl GgufMeta {
    /// Whether this GGUF holds diffusion weights (stable-diffusion.cpp) rather than a language model.
    pub fn is_diffusion(&self) -> bool {
        let arch = self.architecture.as_deref();
        if arch.is_some_and(is_diffusion_arch) {
            return true;
        }
        // New diffusion architectures appear faster than any list, and files converted
        // by stable-diffusion.cpp name none. Every llama.cpp language model has a
        // tokenizer, a context length and a layer count; diffusion weights have none.
        !self.truncated
            && !self.has_tokenizer
            && self.context_length.is_none()
            && self.block_count.is_none()
            && !matches!(arch, Some("t5" | "t5encoder" | "umt5" | "clip"))
    }

    /// KV-cache size in bytes for `ctx` tokens with an f16 cache.
    pub fn kv_cache_bytes(&self, ctx: u64) -> Option<u64> {
        let layers = self.block_count?;
        let heads = self.head_count?;
        let kv_heads = self.head_count_kv.unwrap_or(heads);
        let emb = self.embedding_length?;
        let head_dim = emb.checked_div(heads)?;
        let k = self.key_length.unwrap_or(head_dim);
        let v = self.value_length.unwrap_or(head_dim);
        Some(layers * ctx * kv_heads * (k + v) * 2)
    }

    /// Fraction of weights touched per token (MoE models only read active experts).
    pub fn active_fraction(&self) -> f64 {
        match (self.expert_count, self.expert_used_count) {
            (Some(n), Some(k)) if n > 1 && k > 0 && k < n => {
                // ~75 % of an MoE model's weights live in expert FFNs.
                0.25 + 0.75 * (k as f64 / n as f64)
            }
            _ => 1.0,
        }
    }
}

struct Reader<R: Read> {
    r: R,
}

impl<R: Read> Reader<R> {
    fn u32(&mut self) -> io::Result<u32> {
        let mut b = [0u8; 4];
        self.r.read_exact(&mut b)?;
        Ok(u32::from_le_bytes(b))
    }
    fn u64(&mut self) -> io::Result<u64> {
        let mut b = [0u8; 8];
        self.r.read_exact(&mut b)?;
        Ok(u64::from_le_bytes(b))
    }
    fn skip(&mut self, n: u64) -> io::Result<()> {
        let copied = io::copy(&mut (&mut self.r).take(n), &mut io::sink())?;
        if copied < n {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "eof"));
        }
        Ok(())
    }
    fn string(&mut self) -> io::Result<String> {
        let len = self.u64()?;
        if len > MAX_LEN {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "string too long"));
        }
        let mut buf = vec![0u8; len as usize];
        self.r.read_exact(&mut buf)?;
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    fn scalar_size(t: u32) -> Option<u64> {
        Some(match t {
            0 | 1 | 7 => 1,
            2 | 3 => 2,
            4..=6 => 4,
            10..=12 => 8,
            _ => return None,
        })
    }

    fn scalar(&mut self, t: u32) -> io::Result<Value> {
        let mut b = [0u8; 8];
        let v = match t {
            0 => {
                self.r.read_exact(&mut b[..1])?;
                Value::U64(b[0] as u64)
            }
            1 => {
                self.r.read_exact(&mut b[..1])?;
                Value::I64(b[0] as i8 as i64)
            }
            2 => {
                self.r.read_exact(&mut b[..2])?;
                Value::U64(u16::from_le_bytes([b[0], b[1]]) as u64)
            }
            3 => {
                self.r.read_exact(&mut b[..2])?;
                Value::I64(i16::from_le_bytes([b[0], b[1]]) as i64)
            }
            4 => Value::U64(self.u32()? as u64),
            5 => Value::I64(self.u32()? as i32 as i64),
            6 => Value::F64(f32::from_bits(self.u32()?) as f64),
            7 => {
                self.r.read_exact(&mut b[..1])?;
                Value::Bool(b[0] != 0)
            }
            8 => Value::Str(self.string()?),
            10 => Value::U64(self.u64()?),
            11 => Value::I64(self.u64()? as i64),
            12 => Value::F64(f64::from_bits(self.u64()?)),
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, format!("unknown gguf type {t}"))),
        };
        Ok(v)
    }

    fn value(&mut self, t: u32) -> io::Result<Value> {
        if t != 9 {
            return self.scalar(t);
        }
        let et = self.u32()?;
        let len = self.u64()?;
        if len > MAX_LEN {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "array too long"));
        }
        let mut ints = Vec::new();
        match (et, Self::scalar_size(et)) {
            // Short numeric arrays (per-layer hyper-parameters) are kept.
            (e, Some(_)) if len <= 512 && e != 6 && e != 12 => {
                for _ in 0..len {
                    match self.scalar(et)? {
                        Value::U64(v) => ints.push(v as i64),
                        Value::I64(v) => ints.push(v),
                        Value::Bool(v) => ints.push(v as i64),
                        _ => {}
                    }
                }
            }
            (_, Some(sz)) => self.skip(sz * len)?,
            (8, None) => {
                for _ in 0..len {
                    let l = self.u64()?;
                    if l > MAX_LEN {
                        return Err(io::Error::new(io::ErrorKind::InvalidData, "string too long"));
                    }
                    self.skip(l)?;
                }
            }
            (9, None) => {
                for _ in 0..len {
                    self.value(9)?;
                }
            }
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "bad array type")),
        }
        Ok(Value::Array { len, ints })
    }
}

/// Parse GGUF metadata. Stops gracefully (with `truncated = true`) when the
/// input ends early, which is expected for partial remote reads.
pub fn parse<R: Read>(r: R) -> io::Result<(GgufMeta, HashMap<String, Value>)> {
    let mut rd = Reader { r };
    let mut magic = [0u8; 4];
    rd.r.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a GGUF file"));
    }
    let version = rd.u32()?;
    if !(2..=3).contains(&version) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("unsupported GGUF version {version}")));
    }
    let tensor_count = rd.u64()?;
    let kv_count = rd.u64()?;
    let mut kv = HashMap::new();
    let mut truncated = false;
    for _ in 0..kv_count {
        let res: io::Result<()> = (|| {
            let key = rd.string()?;
            let t = rd.u32()?;
            let v = rd.value(t)?;
            kv.insert(key, v);
            Ok(())
        })();
        match res {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
                truncated = true;
                break;
            }
            Err(e) => return Err(e),
        }
    }
    Ok((summarize(&kv, tensor_count, truncated), kv))
}

fn summarize(kv: &HashMap<String, Value>, tensor_count: u64, truncated: bool) -> GgufMeta {
    let arch = kv.get("general.architecture").and_then(|v| v.as_str()).map(str::to_string);
    let a = arch.clone().unwrap_or_default();
    let get = |suffix: &str| kv.get(&format!("{a}.{suffix}")).and_then(Value::as_u64);
    GgufMeta {
        name: kv.get("general.name").and_then(|v| v.as_str()).map(str::to_string),
        size_label: kv.get("general.size_label").and_then(|v| v.as_str()).map(str::to_string),
        block_count: get("block_count"),
        context_length: get("context_length"),
        embedding_length: get("embedding_length"),
        head_count: get("attention.head_count"),
        head_count_kv: get("attention.head_count_kv"),
        key_length: get("attention.key_length"),
        value_length: get("attention.value_length"),
        expert_count: get("expert_count"),
        expert_used_count: get("expert_used_count"),
        file_type: kv.get("general.file_type").and_then(Value::as_u64),
        architecture: arch,
        tensor_count,
        truncated,
        has_tokenizer: kv.keys().any(|k| k.starts_with("tokenizer.ggml.")),
    }
}

/// Read metadata of a local GGUF file.
pub fn read_file(path: &std::path::Path) -> io::Result<GgufMeta> {
    let f = std::fs::File::open(path)?;
    let (meta, _) = parse(io::BufReader::with_capacity(1 << 20, f))?;
    Ok(meta)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn build_gguf(kvs: &[(&str, u32, Vec<u8>)]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"GGUF");
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&0u64.to_le_bytes());
        b.extend_from_slice(&(kvs.len() as u64).to_le_bytes());
        for (k, t, v) in kvs {
            b.extend_from_slice(&(k.len() as u64).to_le_bytes());
            b.extend_from_slice(k.as_bytes());
            b.extend_from_slice(&t.to_le_bytes());
            b.extend_from_slice(v);
        }
        b
    }
    pub fn s(v: &str) -> Vec<u8> {
        let mut b = (v.len() as u64).to_le_bytes().to_vec();
        b.extend_from_slice(v.as_bytes());
        b
    }
    pub fn u32v(v: u32) -> Vec<u8> {
        v.to_le_bytes().to_vec()
    }

    fn tokens_array(n: usize) -> Vec<u8> {
        let mut b = 8u32.to_le_bytes().to_vec();
        b.extend_from_slice(&(n as u64).to_le_bytes());
        for i in 0..n {
            b.extend_from_slice(&s(&format!("tok{i}")));
        }
        b
    }

    fn sample() -> Vec<u8> {
        build_gguf(&[
            ("general.architecture", 8, s("llama")),
            ("general.name", 8, s("Test Llama")),
            ("llama.block_count", 4, u32v(32)),
            ("llama.context_length", 4, u32v(8192)),
            ("llama.embedding_length", 4, u32v(4096)),
            ("llama.attention.head_count", 4, u32v(32)),
            ("llama.attention.head_count_kv", 4, u32v(8)),
            ("tokenizer.ggml.tokens", 9, tokens_array(1000)),
            ("general.file_type", 4, u32v(15)),
        ])
    }

    #[test]
    fn parses_full_header() {
        let (m, _) = parse(&sample()[..]).unwrap();
        assert_eq!(m.architecture.as_deref(), Some("llama"));
        assert_eq!(m.block_count, Some(32));
        assert_eq!(m.head_count_kv, Some(8));
        assert_eq!(m.file_type, Some(15));
        assert!(!m.truncated);
        // Llama-3-8B-like: 32 layers * 8 kv heads * 128 dim * 2 (k+v) * 2 bytes = 128 KiB / token
        assert_eq!(m.kv_cache_bytes(1), Some(32 * 8 * 256 * 2));
        assert_eq!(m.active_fraction(), 1.0);
    }

    #[test]
    fn truncated_header_keeps_early_keys() {
        let data = sample();
        let cut = &data[..data.len() / 2];
        let (m, _) = parse(cut).unwrap();
        assert!(m.truncated);
        assert_eq!(m.block_count, Some(32));
        assert_eq!(m.file_type, None);
    }

    #[test]
    fn rejects_non_gguf() {
        assert!(parse(&b"NOPE0000000000000000000000"[..]).is_err());
    }

    #[test]
    fn moe_fraction() {
        let m = GgufMeta { expert_count: Some(128), expert_used_count: Some(8), ..Default::default() };
        let f = m.active_fraction();
        assert!(f > 0.29 && f < 0.31, "{f}");
    }
}
