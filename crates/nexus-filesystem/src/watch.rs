//! Change notifications below a storage root (API.md 8, ARCHITECTURE.md 5).
//!
//! [`Watcher`] wraps `ReadDirectoryChangesW` (through `notify`) and reports what changed as paths
//! relative to the root. Events are hints only: they may lie, arrive twice or be missing. The
//! index therefore always re-reads the affected folder (DATABASE.md 11).
//!
//! Events are collected for [`DEBOUNCE`] after the last notification, so a burst of writes becomes
//! one batch. A batch is passed on after [`MAX_BATCH_WAIT`] at the latest, even if events keep
//! arriving.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use notify::event::ModifyKind;
use notify::{Event, EventKind, RecursiveMode, Watcher as NotifyWatcher};

use crate::error::FsError;
use crate::scope::RootHandle;

/// How long events are collected before they are passed on (ARCHITECTURE.md 5).
pub const DEBOUNCE: Duration = Duration::from_millis(200);
/// Longest time a batch is held back while events keep arriving without a quiet gap, for example
/// during a long copy. Without it the index would not change until the copy ended.
pub const MAX_BATCH_WAIT: Duration = Duration::from_secs(1);
/// How often the relay thread checks whether it should stop.
const STOP_POLL: Duration = Duration::from_millis(50);

/// A change below a storage root. Paths are relative to the root and use `\` as separator.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FsEvent {
    /// An entry was created.
    Created(String),
    /// An entry was written or its metadata changed.
    Modified(String),
    /// An entry was removed.
    Removed(String),
    /// An entry was renamed or moved. Both paths are relative to the root.
    Renamed {
        /// The old path.
        from: String,
        /// The new path.
        to: String,
    },
    /// Events were lost or the watcher failed; the caller must compare the whole root.
    ///
    /// `dir` is empty because the platform cannot tell which part of the root is affected.
    Overflow {
        /// The affected folder, if known.
        dir: String,
    },
}

/// A running change watcher for one storage root.
///
/// The watcher owns its platform thread; dropping or [stopping](Self::stop) it ends that thread.
#[derive(Debug)]
pub struct Watcher {
    stop: Arc<AtomicBool>,
    platform: Option<notify::RecommendedWatcher>,
    relay: Option<JoinHandle<()>>,
}

impl Watcher {
    /// Starts watching `root` recursively.
    ///
    /// Returns the watcher and a channel that receives the batched events. The receiver ends when
    /// the watcher stops. Events outside the root are discarded.
    ///
    /// # Errors
    /// Fails if the platform watcher cannot be created or the root cannot be watched, for example
    /// because its volume disappeared.
    pub fn start(root: &RootHandle) -> Result<(Self, Receiver<FsEvent>), FsError> {
        let root_path = PathBuf::from(root.path().as_str());
        let (raw_tx, raw_rx) = channel();
        let mut platform = notify::recommended_watcher(raw_tx).map_err(watcher_error)?;
        // `notify` reports the paths with the prefix that was watched, so they stay absolute.
        platform
            .watch(&root_path, RecursiveMode::Recursive)
            .map_err(watcher_error)?;

        let (event_tx, event_rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let relay = std::thread::Builder::new()
            .name("nexus-watcher".to_owned())
            .spawn(move || relay(root_path, raw_rx, event_tx, thread_stop))
            .map_err(|error| FsError::Io(io::Error::other(format!("watcher thread: {error}"))))?;

        Ok((
            Self {
                stop,
                platform: Some(platform),
                relay: Some(relay),
            },
            event_rx,
        ))
    }

    /// Stops the watcher and waits until its thread ended.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        let Some(relay) = self.relay.take() else {
            return;
        };
        self.stop.store(true, Ordering::Relaxed);
        // Dropping the platform watcher closes the raw channel, which also wakes the relay thread.
        drop(self.platform.take());
        let _ = relay.join();
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn watcher_error(error: notify::Error) -> FsError {
    FsError::Io(io::Error::other(format!("file watcher: {error}")))
}

/// Collects raw notifications and passes them on in batches.
fn relay(
    root: PathBuf,
    raw: Receiver<notify::Result<Event>>,
    out: Sender<FsEvent>,
    stop: Arc<AtomicBool>,
) {
    let mut pending: Vec<FsEvent> = Vec::new();
    let mut deadline: Option<Instant> = None;
    let mut batch_start: Option<Instant> = None;
    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let timeout = deadline.map_or(STOP_POLL, |deadline| {
            deadline
                .saturating_duration_since(Instant::now())
                .clamp(Duration::from_millis(1), STOP_POLL)
        });
        match raw.recv_timeout(timeout) {
            Ok(Ok(event)) => {
                push_event(&root, &event, &mut pending);
                deadline = Some(next_deadline(&mut batch_start));
            }
            Ok(Err(_error)) => {
                // The platform reported a problem; the caller has to compare the whole root.
                // Afterwards the watch is no longer reliable, so the stream ends and the caller
                // can start a new watcher at the current mount point (S3-08).
                pending.push(FsEvent::Overflow { dir: String::new() });
                let _ = flush(&mut pending, &out);
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        // Checked after every event too: a steady stream must not hold the batch back forever.
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            if !flush(&mut pending, &out) {
                return;
            }
            deadline = None;
            batch_start = None;
        }
    }
    let _ = flush(&mut pending, &out);
}

/// `DEBOUNCE` after the latest event, but no later than `MAX_BATCH_WAIT` after the first one.
fn next_deadline(batch_start: &mut Option<Instant>) -> Instant {
    let now = Instant::now();
    let start = *batch_start.get_or_insert(now);
    (now + DEBOUNCE).min(start + MAX_BATCH_WAIT)
}

/// Sends the collected events. Returns `false` when the receiver is gone.
fn flush(pending: &mut Vec<FsEvent>, out: &Sender<FsEvent>) -> bool {
    for event in pending.drain(..) {
        if out.send(event).is_err() {
            return false;
        }
    }
    true
}

fn push_event(root: &Path, event: &Event, out: &mut Vec<FsEvent>) {
    if event.need_rescan() {
        out.push(FsEvent::Overflow { dir: String::new() });
        return;
    }
    match event.kind {
        EventKind::Access(_) => {}
        EventKind::Create(_) => {
            for path in relative_paths(root, &event.paths) {
                out.push(FsEvent::Created(path));
            }
        }
        EventKind::Remove(_) => {
            for path in relative_paths(root, &event.paths) {
                out.push(FsEvent::Removed(path));
            }
        }
        EventKind::Modify(ModifyKind::Name(_)) => {
            let paths = relative_paths(root, &event.paths);
            match paths.as_slice() {
                [from, to] => out.push(FsEvent::Renamed {
                    from: from.clone(),
                    to: to.clone(),
                }),
                // A rename whose other end is unknown is at least a change of the folder.
                [path] => out.push(FsEvent::Modified(path.clone())),
                _ => {
                    for path in paths {
                        out.push(FsEvent::Modified(path));
                    }
                }
            }
        }
        // `Any`, `Other` and content/metadata changes all point at the folder to compare.
        EventKind::Modify(_) | EventKind::Any | EventKind::Other => {
            for path in relative_paths(root, &event.paths) {
                out.push(FsEvent::Modified(path));
            }
        }
    }
}

/// Paths below the root as relative text. Paths outside the root and unreadable names are dropped.
fn relative_paths(root: &Path, paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .filter_map(|path| relative_path(root, path))
        .collect()
}

fn relative_path(root: &Path, path: &Path) -> Option<String> {
    let path = strip_verbatim(path);
    let relative = path.strip_prefix(strip_verbatim(root)).ok()?;
    if relative.as_os_str().is_empty() {
        return None;
    }
    let text = relative.to_str()?.replace('/', "\\");
    // `..` cannot appear in a path that starts with the root, but a crafted event could contain it.
    if text.split('\\').any(|part| part == "..") {
        return None;
    }
    Some(text)
}

/// Removes the `\\?\` prefix that some Windows APIs add.
fn strip_verbatim(path: &Path) -> &Path {
    let text = path.as_os_str().to_str();
    match text.and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) => Path::new(rest),
        None => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_stay_inside_the_root() {
        let root = Path::new(r"C:\root");
        assert_eq!(
            relative_path(root, Path::new(r"C:\root\a\b.txt")).as_deref(),
            Some(r"a\b.txt")
        );
        assert_eq!(relative_path(root, Path::new(r"C:\root")), None);
        assert_eq!(relative_path(root, Path::new(r"C:\rootx\a.txt")), None);
        assert_eq!(relative_path(root, Path::new(r"C:\elsewhere\a.txt")), None);
        assert_eq!(
            relative_path(root, Path::new(r"\\?\C:\root\a.txt")).as_deref(),
            Some("a.txt")
        );
    }

    #[test]
    fn a_continuous_stream_is_still_passed_on() {
        let (raw_tx, raw_rx) = channel();
        let (out_tx, out_rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let relay = std::thread::spawn(move || {
            relay(PathBuf::from(r"C:\root"), raw_rx, out_tx, thread_stop);
        });
        // A new event every 50 ms never leaves a quiet gap of `DEBOUNCE`.
        let started = Instant::now();
        let mut first = None;
        while started.elapsed() < Duration::from_secs(3) {
            let event = Event {
                kind: EventKind::Create(notify::event::CreateKind::File),
                paths: vec![PathBuf::from(r"C:\root\a.txt")],
                attrs: notify::event::EventAttributes::new(),
            };
            raw_tx.send(Ok(event)).unwrap();
            if first.is_none() && out_rx.try_recv().is_ok() {
                first = Some(started.elapsed());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        stop.store(true, Ordering::Relaxed);
        drop(raw_tx);
        relay.join().unwrap();
        let first = first.expect("events are passed on while the stream continues");
        assert!(
            first < MAX_BATCH_WAIT + Duration::from_millis(500),
            "{first:?}"
        );
    }

    #[test]
    fn a_watcher_error_reports_an_overflow_and_ends_the_stream() {
        let (raw_tx, raw_rx) = channel();
        let (out_tx, out_rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let relay_thread = std::thread::spawn(move || {
            relay(PathBuf::from(r"C:\root"), raw_rx, out_tx, thread_stop);
        });

        raw_tx
            .send(Err(notify::Error::generic("test watcher failure")))
            .unwrap();

        let first = out_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(matches!(first, FsEvent::Overflow { .. }));
        assert!(
            matches!(
                out_rx.recv_timeout(Duration::from_secs(1)),
                Err(RecvTimeoutError::Disconnected)
            ),
            "the event stream ends after a watcher error"
        );
        relay_thread.join().unwrap();
    }

    #[test]
    fn rename_events_keep_both_paths() {
        let root = Path::new(r"C:\root");
        let event = Event {
            kind: EventKind::Modify(ModifyKind::Name(notify::event::RenameMode::Both)),
            paths: vec![
                PathBuf::from(r"C:\root\a.txt"),
                PathBuf::from(r"C:\root\b.txt"),
            ],
            attrs: notify::event::EventAttributes::new(),
        };
        let mut events = Vec::new();
        push_event(root, &event, &mut events);
        assert_eq!(
            events,
            [FsEvent::Renamed {
                from: "a.txt".to_owned(),
                to: "b.txt".to_owned(),
            }]
        );
    }
}
