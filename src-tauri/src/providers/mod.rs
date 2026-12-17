pub mod claude;
pub mod dataforseo;
pub mod gemini;
pub mod grok;
pub mod openai;
pub mod perplexity;
pub mod vapi;

use crate::models::{AccountRecord, ProviderKind, ProviderMetric};
use async_trait::async_trait;
use chrono::{DateTime, Datelike, TimeZone, Utc};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("HTTP {status}: {message}")]
    HttpStatus { status: u16, message: String },
    #[error("Network error: {0}")]
    Network(String),
    #[error("Response parse error: {0}")]
    Parse(String),
    #[error("Invalid credentials: {0}")]
    InvalidCredentials(String),
}

#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: String,
}

#[async_trait]
pub trait HttpTransport: Send + Sync {
    async fn send(&self, req: HttpRequest) -> Result<HttpResponse, ProviderError>;
}

#[async_trait]
impl HttpTransport for reqwest::Client {
    async fn send(&self, req: HttpRequest) -> Result<HttpResponse, ProviderError> {
        let method = reqwest::Method::from_bytes(req.method.as_bytes())
            .map_err(|e| ProviderError::Network(format!("Invalid HTTP method: {e}")))?;

        let mut builder = self.request(method, &req.url);
        let mut has_content_type = false;
        for (k, v) in &req.headers {
            if k.eq_ignore_ascii_case("content-type") {
                has_content_type = true;
            }
            builder = builder.header(k.as_str(), v.as_str());
        }
        if let Some(body) = req.body {
            if !has_content_type {
                builder = builder.header("Content-Type", "application/json");
            }
            builder = builder.body(body);
        }

        let resp = builder
            .send()
            .await
            .map_err(|e| ProviderError::Network(e.to_string()))?;

        let status = resp.status().as_u16();
        let mut headers = HashMap::new();
        for (name, value) in resp.headers() {
            if let Ok(val_str) = value.to_str() {
                headers.insert(name.as_str().to_ascii_lowercase(), val_str.to_string());
            }
        }
        let body = resp
            .text()
            .await
            .map_err(|e| ProviderError::Network(e.to_string()))?;

        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}

#[async_trait]
pub trait ProviderAdapter: Send + Sync {
    fn kind(&self) -> ProviderKind;
    async fn fetch_metrics(
        &self,
        transport: &dyn HttpTransport,
        account: &AccountRecord,
    ) -> Result<ProviderMetric, ProviderError>;
}

pub struct ProviderRegistry {
    adapters: HashMap<ProviderKind, Arc<dyn ProviderAdapter>>,
}

impl Default for ProviderRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ProviderRegistry {
    pub fn new() -> Self {
        let mut adapters: HashMap<ProviderKind, Arc<dyn ProviderAdapter>> = HashMap::new();
        adapters.insert(ProviderKind::Openai, Arc::new(openai::OpenAiAdapter::default()));
        adapters.insert(ProviderKind::Vapi, Arc::new(vapi::VapiAdapter::default()));
        adapters.insert(ProviderKind::Claude, Arc::new(claude::ClaudeAdapter::default()));
        adapters.insert(
            ProviderKind::Dataforseo,
            Arc::new(dataforseo::DataForSeoAdapter::default()),
        );
        adapters.insert(
            ProviderKind::Perplexity,
            Arc::new(perplexity::PerplexityAdapter::default()),
        );
        adapters.insert(
            ProviderKind::Gemini,
            Arc::new(gemini::GeminiAdapter::default()),
        );
        adapters.insert(ProviderKind::Grok, Arc::new(grok::GrokAdapter::default()));
        Self { adapters }
    }

    pub fn with_adapter(mut self, adapter: Arc<dyn ProviderAdapter>) -> Self {
        self.adapters.insert(adapter.kind(), adapter);
        self
    }

    pub fn get(&self, kind: ProviderKind) -> Option<&Arc<dyn ProviderAdapter>> {
        self.adapters.get(&kind)
    }
}

pub fn month_bounds_utc() -> (DateTime<Utc>, DateTime<Utc>) {
    let now = Utc::now();
    let start = Utc
        .with_ymd_and_hms(now.year(), now.month(), 1, 0, 0, 0)
        .single()
        .unwrap_or(now);
    (start, now)
}

pub fn parse_json_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
    .filter(|v| v.is_finite())
}

pub fn parse_json_u64(value: &Value) -> Option<u64> {
    match value {
        Value::Number(n) => n.as_u64().or_else(|| n.as_f64().map(|f| f.max(0.0) as u64)),
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

pub fn extract_error_snippet(body: &str) -> String {
    if let Ok(json) = serde_json::from_str::<Value>(body) {
        if let Some(msg) = json
            .pointer("/error/message")
            .or_else(|| json.get("message"))
            .or_else(|| json.get("status_message"))
            .or_else(|| json.get("detail"))
            .and_then(|v| v.as_str())
        {
            return msg.chars().take(220).collect();
        }
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        "Empty response body".to_string()
    } else {
        trimmed.chars().take(220).collect()
    }
}

#[cfg(test)]
pub mod test_support {
    use super::{HttpRequest, HttpResponse, HttpTransport, ProviderError};
    use async_trait::async_trait;

    pub struct MockTransport<F>(pub F);

    #[async_trait]
    impl<F> HttpTransport for MockTransport<F>
    where
        F: Fn(HttpRequest) -> HttpResponse + Send + Sync,
    {
        async fn send(&self, req: HttpRequest) -> Result<HttpResponse, ProviderError> {
            Ok((self.0)(req))
        }
    }

    pub fn header_value<'a>(req: &'a HttpRequest, name: &str) -> Option<&'a str> {
        req.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}
