//! Central request logging with secret redaction (SECURITY.md 7, D-147, S7-01).
//!
//! The pipe server logs every request with its parameters, but never a secret: the value of
//! every field named `secret` and every `Authorization` header is replaced by `[redacted]`.
//! The redaction lives here in one place, not in the one method that accepts a secret.

use nexus_protocol::{Principal, Request};
use serde_json::Value;

/// Replacement text for secret values and authorization headers.
pub const REDACTED: &str = "[redacted]";

/// Recursively replaces the value of every field named `secret` and every `Authorization`
/// header in a JSON value. Other fields stay unchanged.
pub fn redact_params(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, item) in map.iter_mut() {
                let lower = key.to_ascii_lowercase();
                if lower == "secret"
                    || lower == "authorization"
                    || lower.ends_with("-authorization")
                {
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
