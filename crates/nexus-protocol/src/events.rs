//! Server events that clients subscribe to (API.md 5).
//!
//! Events are notifications, not responses: the wire form is a flat object with the member
//! `event` naming the type, for example
//! `{"event": "index.changed", "root_id": "…", "rel_path": "docs"}`.

use serde::{Deserialize, Serialize};

use crate::ids::RootId;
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
