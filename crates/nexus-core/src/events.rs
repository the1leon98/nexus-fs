//! Server events for subscribed clients (API.md 5).

use nexus_protocol::Event;
use tokio::sync::broadcast;

/// Buffer for clients that are slow to read. Older events are dropped, never the client.
const CAPACITY: usize = 256;

/// Fans one event stream out to every subscriber.
#[derive(Debug, Clone)]
pub(crate) struct EventBus {
    sender: broadcast::Sender<Event>,
}

impl EventBus {
    pub(crate) fn new() -> Self {
        let (sender, _) = broadcast::channel(CAPACITY);
        Self { sender }
    }

    /// Creates a receiver for events that are sent from now on.
    pub(crate) fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.sender.subscribe()
    }

    /// Sends an event. Having no subscriber is not an error.
    pub(crate) fn send(&self, event: Event) {
        let _ = self.sender.send(event);
    }
}
