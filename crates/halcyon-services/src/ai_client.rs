//! Native async AI Assistant client supporting Ollama, OpenAI-compatible, and Anthropic Claude
//! APIs with consent-gated structured Halcyon shell tool-calling.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::ServiceError;

/// Supported AI inference provider protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiProviderKind {
    Ollama,
    OpenAiCompatible,
    AnthropicClaude,
}

impl AiProviderKind {
    /// Parses a provider slug from `AiConfig.provider` (e.g. `"ollama"`, `"openai"`, `"claude"`).
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "openai" | "openai-compatible" | "groq" | "openrouter" | "lmstudio" => {
                Self::OpenAiCompatible
            }
            "claude" | "anthropic" => Self::AnthropicClaude,
            _ => Self::Ollama,
        }
    }

    /// Human-readable display label for UI badges.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama Local",
            Self::OpenAiCompatible => "OpenAI API",
            Self::AnthropicClaude => "Claude API",
        }
    }
}

/// Role of a message inside the Halcyon AI Sidebar conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiMessageRole {
    System,
    User,
    Assistant,
}

/// Single conversation message exchanged with the AI model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiChatMessage {
    pub role: AiMessageRole,
    pub content: String,
}

/// Structured Halcyon shell action proposed by the AI assistant.
/// Never executed automatically unless explicitly approved by the user in a consent card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case")]
pub enum AiShellToolCall {
    SetTheme { scheme: String },
    SetGpuMode { mode: String },
    SetWindowLayout { layout: String },
    SetBarEdge { edge: String },
    SetOsdStyle { style: String },
    SwitchWorkspace { workspace: u8 },
    ToggleDarkMode { enabled: bool },
    ToggleDnd { enabled: bool },
    ToggleKeepAwake { enabled: bool },
}

impl AiShellToolCall {
    /// Returns a concise human-readable action description for the Sidebar consent card.
    #[must_use]
    pub fn summary(&self) -> String {
        match self {
            Self::SetTheme { scheme } => format!("Switch theme to `{scheme}`"),
            Self::SetGpuMode { mode } => format!("Set GPU profile to `{mode}`"),
            Self::SetWindowLayout { layout } => format!("Set window layout to `{layout}`"),
            Self::SetBarEdge { edge } => format!("Move 4-Edge Bar to `{edge}`"),
            Self::SetOsdStyle { style } => format!("Change OSD style to `{style}`"),
            Self::SwitchWorkspace { workspace } => format!("Switch to Workspace {workspace}"),
            Self::ToggleDarkMode { enabled } => {
                if *enabled {
                    "Enable Dark Mode".to_string()
                } else {
                    "Enable Light Mode".to_string()
                }
            }
            Self::ToggleDnd { enabled } => {
                if *enabled {
                    "Enable Do Not Disturb".to_string()
                } else {
                    "Disable Do Not Disturb".to_string()
                }
            }
            Self::ToggleKeepAwake { enabled } => {
                if *enabled {
                    "Enable Keep Awake".to_string()
                } else {
                    "Disable Keep Awake".to_string()
                }
            }
        }
    }
}

/// Pending AI shell tool proposal awaiting explicit Approve / Decline user consent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingToolConsent {
    pub id: u64,
    pub call: AiShellToolCall,
    pub summary: String,
}

/// Parsed AI reply along with any extracted consent-gated Halcyon shell tool proposals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiAssistantResponse {
    pub reply_text: String,
    pub tool_calls: Vec<AiShellToolCall>,
    pub model: String,
}

const HALCYON_SYSTEM_PROMPT: &str = "\
You are Halcyon AI, a concise desktop assistant integrated into the Halcyon Windows 11 shell. \
Answer clearly and briefly. When the user explicitly asks to change a Halcyon shell setting, \
you may optionally append a fenced block:\n\
```halcyon-tool\n\
{\"tool\":\"set_theme\",\"scheme\":\"catppuccin-mocha\"}\n\
```\n\
Supported tools: set_theme(scheme), set_gpu_mode(mode: auto|dgpu|igpu|split|low-end), \
set_window_layout(layout: floating|dwindle|master-stack|monocle), set_bar_edge(edge: left|right|top|bottom), \
set_osd_style(style: edge|pill|compact|radial|card|bar), switch_workspace(workspace: 1..9), \
toggle_dark_mode(enabled: bool), toggle_dnd(enabled: bool), toggle_keep_awake(enabled: bool). \
Only propose tools when directly requested.";

/// Multi-provider HTTP client for Ollama, OpenAI-compatible endpoints, and Anthropic Claude.
#[derive(Debug, Clone)]
pub struct AiAssistantClient {
    http: reqwest::Client,
}

impl Default for AiAssistantClient {
    fn default() -> Self {
        Self::new()
    }
}

impl AiAssistantClient {
    /// Creates an HTTP client with sensible local/cloud timeouts.
    #[must_use]
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(45))
            .user_agent("HalcyonShell/0.1")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { http }
    }

    /// Sends conversation history to the configured provider and extracts reply text + tool calls.
    pub async fn send_chat(
        &self,
        provider_slug: &str,
        endpoint_url: &str,
        model: &str,
        allow_tool_calls: bool,
        history: &[AiChatMessage],
    ) -> Result<AiAssistantResponse, ServiceError> {
        let provider = AiProviderKind::parse(provider_slug);
        let base = endpoint_url.trim_end_matches('/');

        let raw_text = match provider {
            AiProviderKind::Ollama => self.send_ollama(base, model, history).await?,
            AiProviderKind::OpenAiCompatible => self.send_openai(base, model, history).await?,
            AiProviderKind::AnthropicClaude => self.send_anthropic(base, model, history).await?,
        };

        let (reply_text, mut tool_calls) = extract_reply_and_tool_calls(&raw_text);
        if !allow_tool_calls {
            tool_calls.clear();
        }

        Ok(AiAssistantResponse {
            reply_text: if reply_text.is_empty() && !tool_calls.is_empty() {
                "Proposed shell action ready for your approval below.".to_string()
            } else {
                reply_text
            },
            tool_calls,
            model: model.to_string(),
        })
    }

    async fn send_ollama(
        &self,
        base: &str,
        model: &str,
        history: &[AiChatMessage],
    ) -> Result<String, ServiceError> {
        let mut msgs = vec![json!({ "role": "system", "content": HALCYON_SYSTEM_PROMPT })];
        for m in history {
            msgs.push(json!({ "role": role_str(m.role), "content": m.content }));
        }
        let url = format!("{base}/api/chat");
        let resp = self
            .http
            .post(&url)
            .json(&json!({
                "model": model,
                "stream": false,
                "messages": msgs,
            }))
            .send()
            .await
            .map_err(|e| ServiceError::Http(Box::new(e)))?;

        if !resp.status().is_success() {
            return Err(ServiceError::InvalidResponse(format!(
                "Ollama HTTP {}",
                resp.status()
            )));
        }

        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| ServiceError::Http(Box::new(e)))?;
        body.get("message")
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_str())
            .map(ToString::to_string)
            .ok_or_else(|| ServiceError::InvalidResponse("missing Ollama message.content".into()))
    }

    async fn send_openai(
        &self,
        base: &str,
        model: &str,
        history: &[AiChatMessage],
    ) -> Result<String, ServiceError> {
        let mut msgs = vec![json!({ "role": "system", "content": HALCYON_SYSTEM_PROMPT })];
        for m in history {
            msgs.push(json!({ "role": role_str(m.role), "content": m.content }));
        }
        let url = if base.ends_with("/v1") {
            format!("{base}/chat/completions")
        } else {
            format!("{base}/v1/chat/completions")
        };

        let mut req = self.http.post(&url).json(&json!({
            "model": model,
            "messages": msgs,
        }));
        if let Ok(key) = std::env::var("HALCYON_AI_API_KEY")
            .or_else(|_| std::env::var("OPENAI_API_KEY"))
        {
            if !key.trim().is_empty() {
                req = req.bearer_auth(key.trim());
            }
        }

        let resp = req
            .send()
            .await
            .map_err(|e| ServiceError::Http(Box::new(e)))?;
        if !resp.status().is_success() {
            return Err(ServiceError::InvalidResponse(format!(
                "OpenAI API HTTP {}",
                resp.status()
            )));
        }
        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| ServiceError::Http(Box::new(e)))?;
        body.get("choices")
            .and_then(|c| c.get(0))
            .and_then(|first| first.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(|s| s.as_str())
            .map(ToString::to_string)
            .ok_or_else(|| {
                ServiceError::InvalidResponse("missing choices[0].message.content".into())
            })
    }

    async fn send_anthropic(
        &self,
        base: &str,
        model: &str,
        history: &[AiChatMessage],
    ) -> Result<String, ServiceError> {
        let api_key = std::env::var("HALCYON_AI_API_KEY")
            .or_else(|_| std::env::var("ANTHROPIC_API_KEY"))
            .unwrap_or_default();
        if api_key.trim().is_empty() {
            return Err(ServiceError::InvalidResponse(
                "ANTHROPIC_API_KEY or HALCYON_AI_API_KEY not set".into(),
            ));
        }

        let msgs: Vec<serde_json::Value> = history
            .iter()
            .filter(|m| m.role != AiMessageRole::System)
            .map(|m| json!({ "role": role_str(m.role), "content": m.content }))
            .collect();

        let url = if base.ends_with("/v1") {
            format!("{base}/messages")
        } else {
            format!("{base}/v1/messages")
        };

        let resp = self
            .http
            .post(&url)
            .header("x-api-key", api_key.trim())
            .header("anthropic-version", "2023-06-01")
            .json(&json!({
                "model": model,
                "max_tokens": 1024,
                "system": HALCYON_SYSTEM_PROMPT,
                "messages": msgs,
            }))
            .send()
            .await
            .map_err(|e| ServiceError::Http(Box::new(e)))?;

        if !resp.status().is_success() {
            return Err(ServiceError::InvalidResponse(format!(
                "Anthropic HTTP {}",
                resp.status()
            )));
        }

        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| ServiceError::Http(Box::new(e)))?;
        let mut combined = String::new();
        if let Some(arr) = body.get("content").and_then(|c| c.as_array()) {
            for item in arr {
                if let Some(txt) = item.get("text").and_then(|t| t.as_str()) {
                    if !combined.is_empty() {
                        combined.push('\n');
                    }
                    combined.push_str(txt);
                }
            }
        }
        if combined.is_empty() {
            return Err(ServiceError::InvalidResponse(
                "missing Anthropic content[].text".into(),
            ));
        }
        Ok(combined)
    }
}

fn role_str(role: AiMessageRole) -> &'static str {
    match role {
        AiMessageRole::System => "system",
        AiMessageRole::User => "user",
        AiMessageRole::Assistant => "assistant",
    }
}

/// Extracts and removes fenced ```` ```halcyon-tool ```` JSON tool blocks from an AI reply.
#[must_use]
pub fn extract_reply_and_tool_calls(raw: &str) -> (String, Vec<AiShellToolCall>) {
    let mut clean_lines = Vec::new();
    let mut tools = Vec::new();
    let mut in_tool_fence = false;
    let mut fence_buf = String::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if !in_tool_fence && trimmed.eq_ignore_ascii_case("```halcyon-tool") {
            in_tool_fence = true;
            fence_buf.clear();
            continue;
        }
        if in_tool_fence {
            if trimmed == "```" {
                in_tool_fence = false;
                if let Ok(call) = serde_json::from_str::<AiShellToolCall>(fence_buf.trim()) {
                    tools.push(call);
                } else if let Ok(calls) =
                    serde_json::from_str::<Vec<AiShellToolCall>>(fence_buf.trim())
                {
                    tools.extend(calls);
                }
                fence_buf.clear();
            } else {
                fence_buf.push_str(line);
                fence_buf.push('\n');
            }
        } else {
            clean_lines.push(line);
        }
    }

    (clean_lines.join("\n").trim().to_string(), tools)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn extracts_multiple_consent_gated_tool_blocks_cleanly() {
        let sample = "Switching your desktop to Catppuccin Mocha and Dwindle tiling.\n\
```halcyon-tool\n\
{\"tool\":\"set_theme\",\"scheme\":\"catppuccin-mocha\"}\n\
```\n\
```halcyon-tool\n\
{\"tool\":\"set_window_layout\",\"layout\":\"dwindle\"}\n\
```";
        let (reply, tools) = extract_reply_and_tool_calls(sample);
        assert_eq!(
            reply,
            "Switching your desktop to Catppuccin Mocha and Dwindle tiling."
        );
        assert_eq!(tools.len(), 2);
        assert_eq!(
            tools[0],
            AiShellToolCall::SetTheme {
                scheme: "catppuccin-mocha".into()
            }
        );
        assert_eq!(
            tools[1],
            AiShellToolCall::SetWindowLayout {
                layout: "dwindle".into()
            }
        );
    }

    #[test]
    fn parses_provider_slugs() {
        assert_eq!(AiProviderKind::parse("ollama"), AiProviderKind::Ollama);
        assert_eq!(
            AiProviderKind::parse("openai"),
            AiProviderKind::OpenAiCompatible
        );
        assert_eq!(
            AiProviderKind::parse("claude"),
            AiProviderKind::AnthropicClaude
        );
    }
}
