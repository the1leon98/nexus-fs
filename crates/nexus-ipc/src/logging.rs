//! Central request logging with secret redaction (SECURITY.md 7, D-147, S7-01).
//!
//! The pipe server logs every request with its parameters, but never a secret: the value of
//! every field named `secret` and every `Authorization` header is replaced by `[redacted]`,
//! and so are file contents, edit texts, reasons and notes (ARCHITECTURE.md 9).
//! The redaction lives here in one place, not in the one method that accepts a secret.

use nexus_protocol::{Principal, Request};
use serde_json::Value;

/// Replacement text for secret values and authorization headers.
pub const REDACTED: &str = "[redacted]";

/// Fields whose value is never logged: secrets and authorization headers (SECURITY.md 7),
/// file contents and edit texts (ARCHITECTURE.md 9), and free-text reasons and notes.
fn is_redacted_field(lower: &str) -> bool {
    matches!(
        lower,
        "secret" | "authorization" | "content" | "old_text" | "new_text" | "reason" | "note"
    ) || lower.ends_with("-authorization")
}

/// Recursively replaces the value of every field named `secret`, every `Authorization`
/// header, and every file content or free-text field in a JSON value. Other fields stay
/// unchanged.
pub fn redact_params(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, item) in map.iter_mut() {
                let lower = key.to_ascii_lowercase();
                if is_redacted_field(&lower) {
                    *item = Value::String(REDACTED.to_owned());
                } else {
                    redact_params(item);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                redact_params(item);
            }
        }
        _ => {}
    }
}

/// Returns the request parameters with every secret and authorization header redacted.
///
/// Used for logging and tests; the secret itself never appears in the result.
#[must_use]
pub fn redacted_request_params(request: &Request) -> Value {
    let Ok(mut value) = serde_json::to_value(request) else {
        return Value::Null;
    };
    let mut params = value
        .as_object_mut()
        .and_then(|object| object.remove("params"))
        .unwrap_or(Value::Null);
    redact_params(&mut params);
    params
}

/// Logs one handled request with principal, method and redacted parameters.
pub fn log_request(principal: &Principal, request: &Request) {
    let params = redacted_request_params(request);
    tracing::info!(
        principal = %principal,
        method = request.method_name(),
        params = %params,
        "request"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_protocol::{AiProvidersSetSecretParams, Request};
    use serde_json::json;

    #[test]
    fn redacts_secret_fields_and_authorization_headers_recursively() {
        let mut value = json!({
            "provider_id": "local-ollama",
            "secret": "sk-test-NEXUS-DO-NOT-LOG",
            "nested": {
                "headers": {
                    "Authorization": "Bearer sk-test-NEXUS-DO-NOT-LOG",
                    "proxy-authorization": "Basic sk-test-NEXUS-DO-NOT-LOG",
                    "X-Other": "kept"
                },
                "items": [{ "SECRET": "sk-test-NEXUS-DO-NOT-LOG" }]
            }
        });
        redact_params(&mut value);
        let text = value.to_string();
        assert!(!text.contains("sk-test-NEXUS-DO-NOT-LOG"), "{text}");
        assert_eq!(value["provider_id"], "local-ollama");
        assert_eq!(value["secret"], REDACTED);
        assert_eq!(value["nested"]["headers"]["Authorization"], REDACTED);
        assert_eq!(value["nested"]["headers"]["proxy-authorization"], REDACTED);
        assert_eq!(value["nested"]["headers"]["X-Other"], "kept");
        assert_eq!(value["nested"]["items"][0]["SECRET"], REDACTED);
    }

    #[test]
    fn file_contents_and_free_text_are_never_logged() {
        // ARCHITECTURE.md 9: no file contents in the log; SECURITY.md: reasons are never logged.
        let mut value = json!({
            "path": "notes/a.txt",
            "content": "FILE-CONTENT-DO-NOT-LOG",
            "reason": "REASON-DO-NOT-LOG",
            "note": "NOTE-DO-NOT-LOG",
            "edits": [{ "old_text": "OLD-DO-NOT-LOG", "new_text": "NEW-DO-NOT-LOG" }]
        });
        redact_params(&mut value);
        let text = value.to_string();
        for leaked in [
            "FILE-CONTENT-DO-NOT-LOG",
            "REASON-DO-NOT-LOG",
            "NOTE-DO-NOT-LOG",
            "OLD-DO-NOT-LOG",
            "NEW-DO-NOT-LOG",
        ] {
            assert!(!text.contains(leaked), "{text}");
        }
        assert_eq!(value["path"], "notes/a.txt");
    }

    #[test]
    fn set_secret_request_is_redacted_centrally() {
        let request = Request::AiProvidersSetSecret(AiProvidersSetSecretParams {
            provider_id: "local-ollama".to_owned(),
            secret: "sk-test-NEXUS-DO-NOT-LOG".to_owned(),
        });
        let params = redacted_request_params(&request);
        assert_eq!(params["provider_id"], "local-ollama");
        assert_eq!(params["secret"], REDACTED);
        assert!(!params.to_string().contains("sk-test-NEXUS-DO-NOT-LOG"));
    }
}
