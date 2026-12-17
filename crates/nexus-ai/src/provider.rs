//! Provider trait and shared request/response types (API.md 7, ARCHITECTURE.md 3.2, D-147).

use std::future::Future;
use std::pin::Pin;

use nexus_protocol::NexusError;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

/// Boxed future used by the [`Provider`] trait without an async-trait dependency.
pub type ProviderFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, NexusError>> + Send + 'a>>;

/// Static information about a configured provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderInfo {
    /// Provider identifier (also the Credential Manager entry name).
    pub provider_id: String,
    /// Base URL of the server.
    pub base_url: String,
    /// Adapter kind, for example `openai_compatible`.
    pub kind: String,
}

/// One chat message in an OpenAI-compatible request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    /// `system`, `user`, or `assistant`.
    pub role: String,
    /// Message text; file contents are embedded by the core as clearly marked data.
    pub content: String,
}

/// A chat completion request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatRequest {
    /// Model name.
    pub model: String,
    /// Conversation messages, oldest first.
    pub messages: Vec<ChatMessage>,
}

/// One item of a streaming chat response.
#[derive(Debug, Clone, PartialEq)]
pub enum ChatChunk {
    /// A text delta from the model.
    Delta {
        /// Text appended to the answer.
        delta: String,
    },
    /// The stream finished normally.
    Done {
        /// Optional token usage reported by the provider.
        usage: Option<serde_json::Value>,
    },
    /// The stream failed after the response started.
    Error {
        /// Mapped protocol error without provider response text.
        error: NexusError,
    },
}

/// Result of `health`: the provider answered and reported its models.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderHealth {
    /// `true` when the provider answered successfully.
    pub ok: bool,
    /// Model identifiers reported by the provider.
    pub models: Vec<String>,
}

/// One file item of a context package built by the core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextItem {
    /// Display path or label of the file.
    pub path: String,
    /// UTF-8 content of the file.
    pub content: String,
}

/// Context package handed to a provider by the core (ARCHITECTURE.md 3.2).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContextPackage {
    /// Files included in the request.
    pub items: Vec<ContextItem>,
    /// Total bytes of all item contents.
    pub total_bytes: u64,
}

impl ContextPackage {
    /// Builds a package and computes its total content size in bytes.
    #[must_use]
    pub fn new(items: Vec<ContextItem>) -> Self {
        let total_bytes = items
            .iter()
            .map(|item| u64::try_from(item.content.len()).unwrap_or(u64::MAX))
            .sum();
        Self { items, total_bytes }
    }
}

/// Outbound AI provider adapter (API.md 7, D-147).
///
/// `chat` returns a receiver fed by a background task. Dropping the receiver cancels the
/// request: the task stops at the next send or when the receiver-closed signal fires.
pub trait Provider: Send + Sync {
    /// Returns static provider information.
    fn info(&self) -> ProviderInfo;

    /// Lists models from `GET {base_url}/v1/models`.
    fn list_models(&self) -> ProviderFuture<'_, Vec<String>>;

    /// Sends a chat request and streams chunks over [`tokio::sync::mpsc::Receiver`].
    fn chat(&self, request: ChatRequest) -> ProviderFuture<'_, mpsc::Receiver<ChatChunk>>;

    /// Checks that the provider answers and returns its model list.
    fn health(&self) -> ProviderFuture<'_, ProviderHealth>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_package_counts_content_bytes() {
        let package = ContextPackage::new(vec![
            ContextItem {
                path: "a.txt".to_owned(),
                content: "hello".to_owned(),
            },
            ContextItem {
                path: "b.txt".to_owned(),
                content: "grüße".to_owned(),
            },
        ]);
        assert_eq!(package.items.len(), 2);
        assert_eq!(package.total_bytes, 5 + "grüße".len() as u64);
    }
}
