//! Collects the duration of the named tracing spans of the core (BUG-005).
//!
//! The core instruments the phases of a file operation (`ops.check`, `ops.write_ahead`, `ops.fs`,
//! `ops.audit`, `index.update`) with `tracing`. This layer records every closed span by name, so the
//! benchmark can print a phase table instead of guessing where a rename spends its time. Nothing is
//! printed during a run; the recorder only keeps durations in memory.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tracing::Subscriber;
use tracing::span::{Attributes, Id};
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::registry::LookupSpan;

/// A layer that stores `span name -> durations`. Share it with the subscriber and read it later.
#[derive(Debug, Clone, Default)]
pub struct PhaseRecorder {
    inner: Arc<Mutex<Inner>>,
}

#[derive(Debug, Default)]
struct Inner {
    open: BTreeMap<u64, (String, Instant)>,
    samples: BTreeMap<String, Vec<Duration>>,
}

impl PhaseRecorder {
    /// The recorded durations, ordered by span name.
    pub fn samples(&self) -> BTreeMap<String, Vec<Duration>> {
        self.inner
            .lock()
            .expect("phase recorder poisoned")
            .samples
            .clone()
    }
}

impl<S> Layer<S> for PhaseRecorder
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
{
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, _context: Context<'_, S>) {
        let name = attributes.metadata().name().to_owned();
        self.inner
            .lock()
            .expect("phase recorder poisoned")
            .open
            .insert(id.into_u64(), (name, Instant::now()));
    }

    fn on_close(&self, id: Id, _context: Context<'_, S>) {
        let mut inner = self.inner.lock().expect("phase recorder poisoned");
        if let Some((name, started)) = inner.open.remove(&id.into_u64()) {
            inner
                .samples
                .entry(name)
                .or_default()
                .push(started.elapsed());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PhaseRecorder;
    use tracing_subscriber::layer::SubscriberExt;

    #[test]
    fn named_spans_are_recorded() {
        let recorder = PhaseRecorder::default();
        let subscriber = tracing_subscriber::registry().with(recorder.clone());
        tracing::subscriber::with_default(subscriber, || {
            let span = tracing::info_span!("ops.test");
            let _entered = span.enter();
        });

        let samples = recorder.samples();
        let values = samples.get("ops.test").expect("span recorded");
        assert_eq!(values.len(), 1);
    }
}
