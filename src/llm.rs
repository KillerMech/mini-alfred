//! Thin OpenAI-compatible client for the local llama-server router.

use crate::config::LlmConfig;
use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::sync::Mutex;

pub struct Llm {
    cfg: LlmConfig,
    http: reqwest::Client,
    /// The router keeps one model loaded and one slot; queue our own requests.
    gate: Mutex<()>,
}

impl Llm {
    pub fn new(cfg: LlmConfig) -> Self {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(cfg.timeout_seconds)).build().unwrap();
        Self { cfg, http, gate: Mutex::new(()) }
    }

    pub fn model(&self) -> &str {
        &self.cfg.model
    }

    /// Returns the assistant message object (content, tool_calls, reasoning_content).
    pub async fn chat(&self, messages: &[Value], tools: Option<&Value>, json_mode: bool, temperature: f32) -> Result<Value> {
        self.chat_n(messages, tools, json_mode, temperature, self.cfg.max_tokens).await
    }

    pub async fn chat_n(&self, messages: &[Value], tools: Option<&Value>, json_mode: bool, temperature: f32, max_tokens: u32) -> Result<Value> {
        self.chat_x(messages, tools, json_mode, temperature, max_tokens, true).await
    }

    /// `think: false` asks the model to skip its reasoning phase. Structured jobs (plans, emails,
    /// weights) come out just as well and many times faster, and can't run out of budget mid-thought.
    async fn chat_x(&self, messages: &[Value], tools: Option<&Value>, json_mode: bool, temperature: f32, max_tokens: u32, think: bool) -> Result<Value> {
        let mut body = json!({
            "model": self.cfg.model,
            "messages": messages,
            "max_tokens": max_tokens,
            "temperature": temperature,
        });
        if let Some(t) = tools {
            body["tools"] = t.clone();
        }
        if json_mode {
            body["response_format"] = json!({"type": "json_object"});
        }
        if !think {
            body["chat_template_kwargs"] = json!({"enable_thinking": false});
        }
        let _turn = self.gate.lock().await;
        let resp = self
            .http
            .post(format!("{}/chat/completions", self.cfg.base_url))
            .json(&body)
            .send()
            .await
            .context("model server unreachable")?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            bail!("model server error {status}: {}", text.chars().take(300).collect::<String>());
        }
        let v: Value = serde_json::from_str(&text)?;
        v["choices"][0]["message"].as_object().map(|m| Value::Object(m.clone())).ok_or_else(|| anyhow!("no message in response"))
    }

    pub async fn json(&self, system: &str, user: &str) -> Result<Value> {
        self.json_n(system, user, self.cfg.max_tokens.max(8192)).await
    }

    /// JSON-mode call with a token budget, retried once if the output doesn't parse
    /// (Gemma's reasoning can eat the budget and truncate the answer).
    pub async fn json_n(&self, system: &str, user: &str, max_tokens: u32) -> Result<Value> {
        let msgs = [json!({"role":"system","content":system}), json!({"role":"user","content":user})];
        let mut last = anyhow!("no attempt");
        for attempt in 0..2 {
            let msg = self.chat_x(&msgs, None, true, if attempt == 0 { 0.6 } else { 0.3 }, max_tokens, false).await?;
            match parse_json(msg["content"].as_str().unwrap_or_default()) {
                Ok(v) => return Ok(v),
                Err(e) => {
                    tracing::warn!("model JSON unparseable (attempt {}): {e}", attempt + 1);
                    last = e;
                }
            }
        }
        Err(last)
    }

    pub async fn healthy(&self) -> bool {
        self.http
            .get(format!("{}/models", self.cfg.base_url))
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .is_ok_and(|r| r.status().is_success())
    }
}

pub fn parse_json(text: &str) -> Result<Value> {
    let t = text.trim();
    let t = t.strip_prefix("```json").or_else(|| t.strip_prefix("```")).unwrap_or(t);
    let t = t.strip_suffix("```").unwrap_or(t).trim();
    if let Ok(v) = serde_json::from_str(t) {
        return Ok(v);
    }
    let (Some(a), Some(b)) = (t.find('{'), t.rfind('}')) else { bail!("no JSON object in model output") };
    Ok(serde_json::from_str(&t[a..=b])?)
}
