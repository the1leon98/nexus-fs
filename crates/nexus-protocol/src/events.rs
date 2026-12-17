//! Server events that clients subscribe to (API.md 5).
//!
//! Events are notifications, not responses: the wire form is a flat object with the member
//! `event` naming the type, for example
//! `{"event": "index.changed", "root_id": "…", "rel_path": "docs"}`.

use serde::{Deserialize, Serialize};

use crate::ids::{OperationId, RootId};
use crate::methods::approvals::{ApprovalRiskDto, ApprovalStatusDto};
use crate::methods::roots::RootStatus;

/// An event that the core sends to subscribed clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "event")]
pub enum Event {
    /// The index of a root made progress.
    #[serde(rename = "index.progress")]
    IndexProgress {
        /// The root that is being indexed.
        root_id: RootId,
        /// Folders that were written so far, including the root.
        folders: u64,
        /// Files that were written so far.
        files: u64,
        /// Whether this run finished.
        done: bool,
    },
    /// A folder of a root changed and the index was updated.
    #[serde(rename = "index.changed")]
    IndexChanged {
        /// The root whose index changed.
        root_id: RootId,
        /// The folder whose content changed, relative to the root; empty for the root itself.
        rel_path: String,
    },
    /// The availability of a root changed, for example because a drive was unplugged.
    #[serde(rename = "root.status_changed")]
    RootStatusChanged {
        /// The affected root.
        root_id: RootId,
        /// The new availability.
        status: RootStatus,
    },
    /// An agent operation waits for a human decision.
    #[serde(rename = "approval.created")]
    ApprovalCreated {
        /// The new approval.
        approval_id: String,
        /// The operation that waits.
        op_id: OperationId,
        /// The agent principal that asked.
        requested_by: String,
        /// Risk classification.
        risk: ApprovalRiskDto,
        /// Deadline in Unix milliseconds.
        expires_at: i64,
    },
    /// A human decided an approval, or it expired.
    #[serde(rename = "approval.decided")]
    ApprovalDecided {
        /// The decided approval.
        approval_id: String,
        /// The operation of the approval.
        op_id: OperationId,
        /// New status: `approved`, `rejected` or `expired`.
        status: ApprovalStatusDto,
        /// Human principal that decided, or `None` for expiry.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        decided_by: Option<String>,
    },
    /// A piece of a streaming AI answer (S7-03, D-147).
    #[serde(rename = "ai.chunk")]
    AiChunk {
        /// Identifier of the running chat request.
        request_id: String,
        /// Text delta from the model.
        delta: String,
    },
    /// A streaming AI answer finished (S7-03, D-147).
    #[serde(rename = "ai.done")]
    AiDone {
        /// Identifier of the running chat request.
        request_id: String,
        /// Optional token usage reported by the provider.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        usage: Option<serde_json::Value>,
    },
    /// A streaming AI answer failed (S7-03, D-147).
    #[serde(rename = "ai.error")]
    AiError {
        /// Identifier of the running chat request.
        request_id: String,
        /// Stable error code, for example `PROVIDER_ERROR`.
        code: String,
        /// Human-readable message without provider response text.
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root_id() -> RootId {
        serde_json::from_value(serde_json::json!("01900000-0000-7000-8000-000000000001")).unwrap()
    }

    #[test]
    fn events_have_a_flat_wire_form() {
        let event = Event::IndexChanged {
            root_id: root_id(),
            rel_path: r"docs".to_owned(),
        };
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["event"], "index.changed");
        assert_eq!(value["rel_path"], "docs");
        assert_eq!(serde_json::from_value::<Event>(value).unwrap(), event);
    }

    #[test]
    fn approval_events_roundtrip() {
        use crate::methods::approvals::{ApprovalRiskDto, ApprovalStatusDto};
        let created = Event::ApprovalCreated {
            approval_id: "01900000-0000-7000-8000-0000000000ee".to_owned(),
            op_id: crate::OperationId::from_uuid(
                uuid::Uuid::parse_str("01900000-0000-7000-8000-0000000000dd").unwrap(),
            ),
            requested_by: "agent:coding-agent".to_owned(),
            risk: ApprovalRiskDto::High,
            expires_at: 1_764_925_200_000,
        };
        let value = serde_json::to_value(&created).unwrap();
        assert_eq!(value["event"], "approval.created");
        assert_eq!(serde_json::from_value::<Event>(value).unwrap(), created);
        let decided = Event::ApprovalDecided {
            approval_id: "01900000-0000-7000-8000-0000000000ee".to_owned(),
            op_id: crate::OperationId::from_uuid(
                uuid::Uuid::parse_str("01900000-0000-7000-8000-0000000000dd").unwrap(),
            ),
            status: ApprovalStatusDto::Rejected,
            decided_by: Some("user:desktop".to_owned()),
        };
        let value = serde_json::to_value(&decided).unwrap();
        assert_eq!(value["event"], "approval.decided");
        assert_eq!(serde_json::from_value::<Event>(value).unwrap(), decided);
    }

    #[test]
    fn ai_events_roundtrip() {
        for event in [
            Event::AiChunk {
                request_id: "req-1".to_owned(),
                delta: "hello".to_owned(),
            },
            Event::AiDone {
                request_id: "req-1".to_owned(),
                usage: Some(serde_json::json!({ "total_tokens": 7 })),
            },
            Event::AiError {
                request_id: "req-1".to_owned(),
                code: "PROVIDER_ERROR".to_owned(),
                message: "The AI provider returned an error".to_owned(),
            },
        ] {
            let value = serde_json::to_value(&event).unwrap();
            assert_eq!(serde_json::from_value::<Event>(value).unwrap(), event);
        }
    }

    #[test]
    fn progress_and_status_events_roundtrip() {
        for event in [
            Event::IndexProgress {
                root_id: root_id(),
                folders: 500,
                files: 10_000,
                done: true,
            },
            Event::RootStatusChanged {
                root_id: root_id(),
                status: RootStatus::Offline,
            },
        ] {
            let json = serde_json::to_string(&event).unwrap();
            assert_eq!(serde_json::from_str::<Event>(&json).unwrap(), event);
        }
    }
}
