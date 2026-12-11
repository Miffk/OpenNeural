//! Running models: llama-server (LLM), whisper-cli (speech), sd-cli (images / video).

pub mod diffusion;
pub mod llm;
pub mod snapback;
pub mod whisper;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Ring buffer with the last lines of an engine's output (shown on errors).
#[derive(Clone, Default)]
pub struct LogBuffer(Arc<Mutex<VecDeque<String>>>);

impl LogBuffer {
    pub fn push(&self, line: impl Into<String>) {
        let mut q = self.0.lock().unwrap();
        if q.len() >= 300 {
            q.pop_front();
        }
        q.push_back(line.into());
    }
    pub fn tail(&self, n: usize) -> String {
        let q = self.0.lock().unwrap();
        let skip = q.len().saturating_sub(n);
        q.iter().skip(skip).cloned().collect::<Vec<_>>().join("\n")
    }
    pub fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().iter().cloned().collect()
    }
}

/// Split a user-provided argument string, honouring simple quotes.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => quote = Some(c),
            (None, c) if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A pseudo-random seed without pulling in a RNG crate.
pub fn random_seed() -> i64 {
    let b = uuid::Uuid::new_v4().as_u128();
    ((b >> 64) as u64 % 2_147_483_647) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_split() {
        assert_eq!(split_args(r#"--foo 1 --bar "a b" -x"#), vec!["--foo", "1", "--bar", "a b", "-x"]);
        assert!(split_args("   ").is_empty());
    }
}
