//! Client for OpenAI-compatible chat-completion APIs (llama.cpp's server, vLLM,
//! Ollama, MLX servers and hosted APIs all speak it).

use std::collections::BTreeMap;
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::Value;

use crate::spec::ProviderSpec;

/// One HTTP client per provider: providers on loopback bypass any configured
/// HTTP proxy, so owned inference never leaves the machine through a proxy.
#[derive(Clone)]
pub struct Clients {
    clients: BTreeMap<String, reqwest::Client>,
}

impl Clients {
    pub fn new(providers: &[ProviderSpec]) -> Result<Self> {
        let mut clients = BTreeMap::new();
        for p in providers {
            let timeout = p
                .timeout
                .as_deref()
                .map(crate::workspace::parse_duration)
                .transpose()?
                .unwrap_or(Duration::from_secs(120));
            let mut b = reqwest::Client::builder()
                .timeout(timeout)
                .connect_timeout(Duration::from_secs(10));
            if is_loopback_url(&p.base_url) {
                b = b.no_proxy();
            }
            clients.insert(p.name.clone(), b.build()?);
        }
        Ok(Self { clients })
    }

    /// POST `{base_url}/chat/completions`. Returns the response for the caller
    /// to stream or parse. The provider's own key is added here.
    pub async fn chat(&self, p: &ProviderSpec, body: &Value) -> Result<reqwest::Response> {
        let client = self
            .clients
            .get(&p.name)
            .with_context(|| format!("no client for provider {}", p.name))?;
        let url = format!("{}/chat/completions", p.base_url.trim_end_matches('/'));
        let mut req = client.post(&url).json(body);
        if let Some(var) = &p.api_key_env {
            let key = std::env::var(var).with_context(|| {
                format!("provider {}: environment variable {var} is not set", p.name)
            })?;
            req = req.bearer_auth(key);
        }
        req.send()
            .await
            .with_context(|| format!("provider {} ({url}) unreachable", p.name))
    }
}

pub fn is_loopback_url(url: &str) -> bool {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let host = rest.split('/').next().unwrap_or("");
    let host = if let Some(h) = host.strip_prefix('[') {
        h.split(']').next().unwrap_or("")
    } else {
        host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host)
    };
    host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Text of the first choice of a non-streaming chat completion.
pub fn completion_text(resp: &Value) -> Option<&str> {
    resp.pointer("/choices/0/message/content")
        .and_then(Value::as_str)
}

/// (prompt_tokens, completion_tokens) if the provider reported usage.
pub fn usage(resp: &Value) -> (Option<u64>, Option<u64>) {
    let u = resp.get("usage");
    (
        u.and_then(|u| u.get("prompt_tokens"))
            .and_then(Value::as_u64),
        u.and_then(|u| u.get("completion_tokens"))
            .and_then(Value::as_u64),
    )
}

pub fn cost_usd(p: &ProviderSpec, prompt: Option<u64>, completion: Option<u64>) -> Option<f64> {
    if p.cost_per_1k_input == 0.0 && p.cost_per_1k_output == 0.0 {
        return Some(0.0);
    }
    Some(
        prompt? as f64 / 1000.0 * p.cost_per_1k_input
            + completion? as f64 / 1000.0 * p.cost_per_1k_output,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_detection() {
        assert!(is_loopback_url("http://127.0.0.1:8081/v1"));
        assert!(is_loopback_url("http://localhost/v1"));
        assert!(is_loopback_url("http://[::1]:9000/v1"));
        assert!(!is_loopback_url("https://api.example.com/v1"));
        assert!(!is_loopback_url("http://10.0.0.5:8000/v1"));
    }
}
