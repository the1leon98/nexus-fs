//! Background indexing: scan or reconcile every root, then watch it (S3-05).
//!
//! One task per root runs in the background. It first compares the root with the index (or scans it
//! completely when it was never scanned), then watches it and applies changes. A second task
//! checks every [`VOLUME_CHECK_INTERVAL`] whether the volumes are still present, so an unplugged
//! drive is reported and its entries stay untouched (DATABASE.md 11).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use nexus_db::Db;
use nexus_db::repo::roots::{self, StorageRoot};
use nexus_filesystem::FsEvent;
use nexus_index::{EventSummary, Indexer, ScanProgress};
use nexus_protocol::{Event, IndexStatusInfo, RootId, RootStatus};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::audit::now_ms;
use crate::events::EventBus;

/// How often the presence of the volumes is checked.
pub(crate) const VOLUME_CHECK_INTERVAL: Duration = Duration::from_secs(5);
/// Upper bound for a background task to stop.
const STOP_TIMEOUT: Duration = Duration::from_secs(5);
/// How often progress events are sent at most.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);
/// How long a missing file with a stable file ID is kept before it is deleted (D-140).
const PENDING_DELETE_GRACE: Duration = Duration::from_secs(2);
/// First wait before a root whose indexing failed is tried again.
const RETRY_BASE: Duration = Duration::from_secs(10);
/// Longest wait between two attempts for a root that keeps failing.
const RETRY_MAX: Duration = Duration::from_secs(300);
/// A watcher that ran this long is healthy: its end restarts the base wait instead of growing it.
const HEALTHY_WATCH: Duration = Duration::from_secs(600);

/// Decides whether a volume is currently present. Tests replace it to simulate an unplugged drive.
type VolumeProbe = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// Starts and stops the background tasks of all storage roots.
#[derive(Clone)]
pub(crate) struct IndexService {
    inner: Arc<Inner>,
}

struct Inner {
    db: Db,
    indexer: Indexer,
    events: EventBus,
    roots: Mutex<HashMap<RootId, RootRuntime>>,
    /// One content worker per root; it handles full and file-only runs one after another.
    content: Mutex<HashMap<RootId, ContentRuntime>>,
    /// Roots that are being removed; they must not be started again by the monitor.
    paused: Mutex<HashSet<RootId>>,
    /// Growing wait after a root failed to index, so a permanent error is not retried every sweep.
    retries: Mutex<HashMap<RootId, Retry>>,
    progress: Mutex<HashMap<RootId, Progress>>,
    statuses: Mutex<HashMap<RootId, RootStatus>>,
    volumes: VolumeProbe,
    generation: AtomicI64,
    shutdown: watch::Sender<bool>,
    monitor: Mutex<Option<JoinHandle<()>>>,
}

/// A running task of one root together with the handles that stop it.
struct RootRuntime {
    cancel: Arc<AtomicBool>,
    stop: watch::Sender<bool>,
    task: Option<JoinHandle<()>>,
}

/// The content worker of one root and the channel that feeds it.
struct ContentRuntime {
    jobs: mpsc::UnboundedSender<ContentJob>,
    task: JoinHandle<()>,
}

/// One unit of content extraction (S4-04).
enum ContentJob {
    /// Extract the text of every small file of the root.
    Full,
    /// Extract the text of these files only, after watcher events.
    Files(Vec<String>),
}

/// Last reported counters of one root.
#[derive(Debug, Clone, Copy, Default)]
struct Progress {
    folders: u64,
    files: u64,
    done: bool,
}

/// When a failed root may be tried again and how often it already failed.
#[derive(Debug, Clone, Copy)]
struct Retry {
    failures: u32,
    next_attempt: Instant,
}

/// The wait after `failures` consecutive failed attempts: base doubled per failure, capped.
fn retry_delay(failures: u32) -> Duration {
    let doublings = failures.saturating_sub(1).min(6);
    (RETRY_BASE * 2u32.pow(doublings)).min(RETRY_MAX)
}

/// Merges a queued content job into a running batch; a full run always wins.
fn merge_content_job(job: ContentJob, full: &mut bool, files: &mut Vec<String>) {
    match job {
        ContentJob::Full => *full = true,
        ContentJob::Files(paths) => files.extend(paths),
    }
}

/// Waits until the earliest deferred deletion is due; without one it never resolves.
async fn wait_until_due(due: Option<Instant>) {
    match due {
        Some(due) => tokio::time::sleep_until(tokio::time::Instant::from_std(due)).await,
        None => std::future::pending().await,
    }
}

/// Locks a mutex and ignores poisoning: a panicked task must not stop the index for everybody.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl std::fmt::Debug for IndexService {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("IndexService")
    }
}

impl IndexService {
    pub(crate) fn new(db: Db, events: EventBus) -> Self {
        let volumes: VolumeProbe =
            Arc::new(|volume_id| nexus_filesystem::volume_by_id(volume_id).is_ok());
        Self::with_volumes(db, events, volumes)
    }

    fn with_volumes(db: Db, events: EventBus, volumes: VolumeProbe) -> Self {
        let (shutdown, _) = watch::channel(false);
        Self {
            inner: Arc::new(Inner {
                indexer: Indexer::new(db.clone()),
                db,
                events,
                roots: Mutex::new(HashMap::new()),
                content: Mutex::new(HashMap::new()),
                paused: Mutex::new(HashSet::new()),
                retries: Mutex::new(HashMap::new()),
                progress: Mutex::new(HashMap::new()),
                statuses: Mutex::new(HashMap::new()),
                volumes,
                generation: AtomicI64::new(now_ms()),
                shutdown,
                monitor: Mutex::new(None),
            }),
        }
    }

    /// Starts the monitor task. It indexes all existing roots and then checks the volumes.
    pub(crate) fn spawn(&self) {
        let service = self.clone();
        let task = tokio::spawn(async move {
            service.run_monitor().await;
        });
        *lock(&self.inner.monitor) = Some(task);
    }

    /// Aggregated index progress for `system.status`.
    ///
    /// `last_finished_at` comes from `scan_runs` so that the status bar shows the real time of the
    /// last run instead of the moment the app was opened (S4-00).
    pub(crate) fn status(&self, last_finished_at: Option<i64>) -> Option<IndexStatusInfo> {
        let progress = lock(&self.inner.progress);
        if progress.is_empty() {
            return None;
        }
        Some(IndexStatusInfo {
            scanning: progress.values().any(|entry| !entry.done),
            folders: progress.values().map(|entry| entry.folders).sum(),
            files: progress.values().map(|entry| entry.files).sum(),
            last_finished_at,
        })
    }

    /// Starts indexing and watching a new root. Returns once its task is registered.
    pub(crate) async fn add_root(&self, root: StorageRoot) {
        self.ensure_started(root).await;
    }

    /// Stops everything that belongs to a root. Called before its database rows are deleted.
    pub(crate) async fn remove_root(&self, root_id: RootId) {
        lock(&self.inner.paused).insert(root_id);
        self.stop_root(root_id).await;
        lock(&self.inner.progress).remove(&root_id);
        lock(&self.inner.statuses).remove(&root_id);
        lock(&self.inner.retries).remove(&root_id);
    }

    /// Releases a root that was paused for removal when the removal did not happen.
    ///
    /// The monitor starts it again on its next sweep. This keeps a failed `roots.remove` from
    /// excluding the root until the next start of the application (S3-08).
    pub(crate) fn resume_root(&self, root_id: RootId) {
        lock(&self.inner.paused).remove(&root_id);
    }

    /// Test hook: whether a root is currently held back from indexing.
    #[cfg(test)]
    pub(crate) fn is_paused(&self, root_id: RootId) -> bool {
        lock(&self.inner.paused).contains(&root_id)
    }

    /// Stops all tasks in an orderly way.
    pub(crate) async fn shutdown(&self) {
        let _ = self.inner.shutdown.send(true);
        let monitor = lock(&self.inner.monitor).take();
        if let Some(mut monitor) = monitor {
            match tokio::time::timeout(STOP_TIMEOUT, &mut monitor).await {
                Ok(_) => {}
                Err(_) => monitor.abort(),
            }
        }
        let roots: Vec<RootId> = lock(&self.inner.roots).keys().copied().collect();
        for root_id in roots {
            self.stop_root(root_id).await;
        }
    }

    async fn run_monitor(self) {
        let mut shutdown = self.inner.shutdown.subscribe();
        self.sweep().await;
        loop {
            tokio::select! {
                () = tokio::time::sleep(VOLUME_CHECK_INTERVAL) => {}
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        return;
                    }
                }
            }
            if *shutdown.borrow() {
                return;
            }
            self.sweep().await;
        }
    }

    /// Compares the stored roots with the volumes that are present right now.
    async fn sweep(&self) {
        // The running roots are taken BEFORE the database is read. `roots.add` stores a root before
        // it starts it, so every running root is in the list read afterwards unless it was really
        // removed. The other order let a root that was added in between look removed: it was
        // stopped and paused until the next start of the app.
        let known: Vec<RootId> = lock(&self.inner.roots).keys().copied().collect();
        let stored = match self.stored_roots().await {
            Ok(roots) => roots,
            Err(error) => {
                tracing::warn!(%error, "roots could not be read for the volume check");
                return;
            }
        };
        for root_id in known {
            if !stored.iter().any(|root| root.root_id == root_id) {
                self.remove_root(root_id).await;
            }
        }
        for root in stored {
            let root_id = root.root_id;
            let present = (self.inner.volumes)(&root.volume_id);
            let running = lock(&self.inner.roots).contains_key(&root_id);
            if present {
                if !running && self.retry_ready(root_id) {
                    self.ensure_started(root).await;
                }
            } else if running {
                self.mark_offline(root_id).await;
            } else if lock(&self.inner.statuses).get(&root_id) != Some(&RootStatus::Offline) {
                self.set_status(root_id, RootStatus::Offline);
            }
        }
    }

    /// Whether a failed root waited long enough for its next attempt.
    fn retry_ready(&self, root_id: RootId) -> bool {
        lock(&self.inner.retries)
            .get(&root_id)
            .is_none_or(|retry| Instant::now() >= retry.next_attempt)
    }

    /// Remembers a failed attempt and the growing wait before the next one.
    fn record_failure(&self, root_id: RootId) {
        let mut retries = lock(&self.inner.retries);
        let failures = retries
            .get(&root_id)
            .map_or(1, |retry| retry.failures.saturating_add(1));
        let delay = retry_delay(failures);
        retries.insert(
            root_id,
            Retry {
                failures,
                next_attempt: Instant::now() + delay,
            },
        );
        tracing::warn!(
            %root_id,
            failures,
            delay_seconds = delay.as_secs(),
            "indexing a root failed; the next attempt is delayed"
        );
    }

    /// Forgets earlier failures after a successful start.
    fn clear_failures(&self, root_id: RootId) {
        lock(&self.inner.retries).remove(&root_id);
    }

    async fn stored_roots(&self) -> nexus_db::Result<Vec<StorageRoot>> {
        let mut conn = self.inner.db.read().await?;
        roots::list(&mut conn).await
    }

    async fn ensure_started(&self, root: StorageRoot) {
        let root_id = root.root_id;
        if lock(&self.inner.paused).contains(&root_id)
            || lock(&self.inner.roots).contains_key(&root_id)
        {
            return;
        }
        if !(self.inner.volumes)(&root.volume_id) {
            self.set_status(root_id, RootStatus::Offline);
            return;
        }
        let (stop, stop_rx) = watch::channel(false);
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut running = lock(&self.inner.roots);
            if running.contains_key(&root_id) {
                return;
            }
            running.insert(
                root_id,
                RootRuntime {
                    cancel: Arc::clone(&cancel),
                    stop,
                    task: None,
                },
            );
        }
        *lock(&self.inner.progress).entry(root_id).or_default() = Progress::default();
        let task = tokio::spawn(self.clone().run_root(root, cancel, stop_rx));
        let mut running = lock(&self.inner.roots);
        if let Some(runtime) = running.get_mut(&root_id) {
            runtime.task = Some(task);
        } else {
            task.abort();
        }
    }

    /// Stops the tasks of one root; the index entries stay.
    async fn stop_root(&self, root_id: RootId) {
        let Some(mut runtime) = lock(&self.inner.roots).remove(&root_id) else {
            return;
        };
        runtime.cancel.store(true, Ordering::Relaxed);
        self.stop_content(root_id).await;
        self.finish_progress(root_id);
        let _ = runtime.stop.send(true);
        if let Some(mut task) = runtime.task.take() {
            match tokio::time::timeout(STOP_TIMEOUT, &mut task).await {
                Ok(_) => {}
                Err(_) => {
                    tracing::warn!(%root_id, "index task did not stop in time");
                    task.abort();
                }
            }
        }
        self.clear_failures(root_id);
    }

    async fn mark_offline(&self, root_id: RootId) {
        self.stop_root(root_id).await;
        self.clear_failures(root_id);
        self.set_status(root_id, RootStatus::Offline);
    }

    /// Queues a full or file-only content run for a root.
    ///
    /// The worker of a root runs one job after another, so content extraction never competes with
    /// itself and never runs while the root is scanned (the worker exists only after a scan).
    fn content_changed(&self, root: &StorageRoot, files: &[String], reconcile: bool) {
        if !reconcile && files.is_empty() {
            return;
        }
        let root_id = root.root_id;
        let jobs = {
            let mut content = lock(&self.inner.content);
            match content.get(&root_id) {
                Some(runtime) => runtime.jobs.clone(),
                None => {
                    let Some(cancel) = lock(&self.inner.roots)
                        .get(&root_id)
                        .map(|runtime| Arc::clone(&runtime.cancel))
                    else {
                        return;
                    };
                    let (jobs, receiver) = mpsc::unbounded_channel();
                    let task = tokio::spawn(self.clone().run_content(
                        root.clone(),
                        receiver,
                        Arc::clone(&cancel),
                    ));
                    content.insert(
                        root_id,
                        ContentRuntime {
                            jobs: jobs.clone(),
                            task,
                        },
                    );
                    jobs
                }
            }
        };
        let job = if reconcile {
            ContentJob::Full
        } else {
            ContentJob::Files(files.to_vec())
        };
        if jobs.send(job).is_err() {
            lock(&self.inner.content).remove(&root_id);
        }
    }

    /// Stops the content worker of a root. Nothing of it survives.
    async fn stop_content(&self, root_id: RootId) {
        let Some(runtime) = lock(&self.inner.content).remove(&root_id) else {
            return;
        };
        runtime.task.abort();
        let _ = runtime.task.await;
    }

    /// Stops every content worker, for example when content search is switched off while a run is
    /// still writing (S4-04).
    pub(crate) async fn stop_all_content(&self) {
        let runtimes: Vec<ContentRuntime> = {
            let mut content = lock(&self.inner.content);
            content.drain().map(|(_, runtime)| runtime).collect()
        };
        for runtime in runtimes {
            runtime.task.abort();
            let _ = runtime.task.await;
        }
    }

    /// Runs queued content jobs of one root, one after another, with the current settings.
    async fn run_content(
        self,
        root: StorageRoot,
        mut jobs: mpsc::UnboundedReceiver<ContentJob>,
        cancel: Arc<AtomicBool>,
    ) {
        let root_id = root.root_id;
        while let Some(first) = jobs.recv().await {
            let mut full = false;
            let mut files = Vec::new();
            merge_content_job(first, &mut full, &mut files);
            while let Ok(job) = jobs.try_recv() {
                merge_content_job(job, &mut full, &mut files);
            }
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let (enabled, max_bytes) =
                match crate::settings::content_index_settings(&self.inner.db).await {
                    Ok(settings) => settings,
                    Err(error) => {
                        tracing::warn!(%root_id, %error, "the content settings could not be read");
                        continue;
                    }
                };
            if !enabled {
                // Switching the setting off already cleared the stored text.
                continue;
            }
            let result = if full {
                self.inner
                    .indexer
                    .index_content(&root, max_bytes, Arc::clone(&cancel))
                    .await
            } else {
                self.inner
                    .indexer
                    .index_files(&root, &files, max_bytes, Arc::clone(&cancel))
                    .await
            };
            match result {
                Ok(summary) => {
                    tracing::debug!(
                        %root_id,
                        indexed = summary.indexed,
                        unchanged = summary.unchanged,
                        skipped = summary.skipped,
                        "content run finished"
                    );
                }
                Err(error) => {
                    tracing::warn!(%root_id, %error, "content extraction failed");
                }
            }
            if cancel.load(Ordering::Relaxed) {
                return;
            }
        }
    }

    fn set_status(&self, root_id: RootId, status: RootStatus) {
        let previous = lock(&self.inner.statuses).insert(root_id, status);
        if previous != Some(status) {
            self.inner
                .events
                .send(Event::RootStatusChanged { root_id, status });
        }
    }

    fn next_generation(&self) -> i64 {
        self.inner.generation.fetch_add(1, Ordering::Relaxed)
    }

    fn update_progress(&self, root_id: RootId, folders: u64, files: u64, done: bool) {
        let mut progress = lock(&self.inner.progress);
        let entry = progress.entry(root_id).or_default();
        entry.folders = folders;
        entry.files = files;
        entry.done = done;
    }

    fn finish_progress(&self, root_id: RootId) {
        let mut progress = lock(&self.inner.progress);
        if let Some(entry) = progress.get_mut(&root_id) {
            entry.done = true;
        }
    }

    fn emit_progress(&self, root_id: RootId, folders: u64, files: u64, done: bool) {
        self.inner.events.send(Event::IndexProgress {
            root_id,
            folders,
            files,
            done,
        });
    }

    /// Builds the progress callback: the counters are always current, the events are throttled.
    fn progress_callback(&self, root_id: RootId) -> impl FnMut(ScanProgress) + Send + 'static {
        let service = self.clone();
        let mut last_event = Instant::now() - PROGRESS_INTERVAL;
        move |progress: ScanProgress| {
            service.update_progress(root_id, progress.folders, progress.files, false);
            if last_event.elapsed() >= PROGRESS_INTERVAL {
                last_event = Instant::now();
                service.emit_progress(root_id, progress.folders, progress.files, false);
            }
        }
    }

    /// Scans or compares one root, then watches it until it is stopped.
    async fn run_root(
        self,
        root: StorageRoot,
        cancel: Arc<AtomicBool>,
        stop: watch::Receiver<bool>,
    ) {
        let root_id = root.root_id;
        self.clone().run_root_inner(root, cancel, stop).await;
        // The task is over; a later volume check may start it again.
        lock(&self.inner.roots).remove(&root_id);
        self.stop_content(root_id).await;
    }

    async fn run_root_inner(
        self,
        root: StorageRoot,
        cancel: Arc<AtomicBool>,
        mut stop: watch::Receiver<bool>,
    ) {
        let root_id = root.root_id;
        if *stop.borrow() {
            return;
        }
        if !(self.inner.volumes)(&root.volume_id) {
            self.set_status(root_id, RootStatus::Offline);
            self.clear_failures(root_id);
            return;
        }
        self.set_status(root_id, RootStatus::Scanning);
        let generation = self.next_generation();
        let full_scan = root.last_full_scan_at.is_none();
        let progress = self.progress_callback(root_id);
        let result: nexus_index::Result<()> = if full_scan {
            self.inner
                .indexer
                .scan_root(&root, generation, progress, Arc::clone(&cancel))
                .await
                .map(|_| ())
        } else {
            self.inner
                .indexer
                .reconcile_root(&root, generation, progress, Arc::clone(&cancel))
                .await
                .map(|_| ())
        };
        let counters = {
            let progress = lock(&self.inner.progress).get(&root_id).copied();
            progress.unwrap_or_default()
        };
        self.update_progress(root_id, counters.folders, counters.files, true);

        match result {
            Ok(_) if !cancel.load(Ordering::Relaxed) => {}
            Ok(_) => {
                self.emit_progress(root_id, counters.folders, counters.files, true);
                return;
            }
            Err(error) => {
                tracing::warn!(%root_id, %error, "indexing a root failed");
                self.emit_progress(root_id, counters.folders, counters.files, true);
                let status = match error {
                    nexus_index::IndexError::VolumeUnavailable(_)
                    | nexus_index::IndexError::NoMountPoint(_) => RootStatus::Offline,
                    _ => RootStatus::Error,
                };
                self.set_status(root_id, status);
                self.record_failure(root_id);
                return;
            }
        }
        self.clear_failures(root_id);

        // Content extraction starts only after the scan of this root finished (S4-04).
        self.content_changed(&root, &[], true);

        if full_scan {
            self.mark_full_scan(root_id).await;
        }
        if *stop.borrow() {
            return;
        }

        let (watcher, events) = match self.inner.indexer.watch_root(&root).await {
            Ok(watcher) => watcher,
            Err(error) => {
                tracing::warn!(%root_id, %error, "a root cannot be watched");
                self.emit_progress(root_id, counters.folders, counters.files, true);
                self.set_status(root_id, RootStatus::Error);
                self.record_failure(root_id);
                return;
            }
        };
        // `done` is reported only once the watcher is installed, so a change right after `done`
        // cannot fall between the scan and the watcher.
        self.emit_progress(root_id, counters.folders, counters.files, true);
        self.set_status(root_id, RootStatus::Online);
        let watcher_started = Instant::now();
        let (sender, mut receiver) = mpsc::unbounded_channel::<FsEvent>();
        let pump = tokio::task::spawn_blocking(move || {
            while let Ok(event) = events.recv() {
                if sender.send(event).is_err() {
                    break;
                }
            }
        });

        if self.consume_events(&root, &mut stop, &mut receiver).await {
            self.watcher_ended(root_id, watcher_started.elapsed());
        }
        drop(watcher);
        let _ = pump.await;
    }

    /// Applies events until the root is stopped or the watcher ends.
    ///
    /// A watcher that ends or reports an error closes its channel (S3-08), so the root task ends
    /// here and the monitor can start it again at the current mount point of the volume. Returns
    /// `true` when the watcher ended on its own; a stop from the service returns `false`.
    async fn consume_events(
        &self,
        root: &StorageRoot,
        stop: &mut watch::Receiver<bool>,
        receiver: &mut mpsc::UnboundedReceiver<FsEvent>,
    ) -> bool {
        // Deferred deletions and the moment they are due (D-140). Paths are inserted once; a
        // repeated notice does not move the deadline.
        let mut pending: HashMap<String, Instant> = HashMap::new();
        loop {
            let next_due = pending.values().min().copied();
            tokio::select! {
                changed = stop.changed() => {
                    if changed.is_err() || *stop.borrow() {
                        // Pending deletions are dropped; the comparison at the next start cleans up.
                        return false;
                    }
                }
                event = receiver.recv() => {
                    let Some(first) = event else { return true; };
                    let mut batch = vec![first];
                    while let Ok(event) = receiver.try_recv() {
                        batch.push(event);
                    }
                    self.apply_events(root, &batch, &mut pending).await;
                }
                () = wait_until_due(next_due) => {
                    let now = Instant::now();
                    let due: Vec<String> = pending
                        .iter()
                        .filter(|(_, due)| **due <= now)
                        .map(|(path, _)| path.clone())
                        .collect();
                    for path in &due {
                        pending.remove(path);
                    }
                    if !due.is_empty() {
                        self.apply_pending_deletes(root, &due).await;
                    }
                }
            }
        }
    }

    /// Handles a watcher that ended on its own (S4-00).
    ///
    /// A watcher that ended counts as a failed attempt, so the monitor waits before the next try.
    /// One that worked for at least [`HEALTHY_WATCH`] resets the growing wait first, because the
    /// end is then not a permanent error.
    fn watcher_ended(&self, root_id: RootId, ran_for: Duration) {
        if ran_for >= HEALTHY_WATCH {
            self.clear_failures(root_id);
        }
        self.record_failure(root_id);
        self.set_status(root_id, RootStatus::Error);
    }

    async fn apply_events(
        &self,
        root: &StorageRoot,
        batch: &[FsEvent],
        pending: &mut HashMap<String, Instant>,
    ) {
        let generation = self.next_generation();
        match self
            .inner
            .indexer
            .apply_events(root, batch, generation)
            .await
        {
            Ok(summary) => {
                // Remember the first deadline of every path; a repeated notice keeps it (D-140).
                let due = Instant::now() + PENDING_DELETE_GRACE;
                for path in &summary.pending_deletes {
                    pending.entry(path.clone()).or_insert(due);
                }
                self.report_changes(root, &summary);
            }
            Err(error) => {
                tracing::warn!(root_id = %root.root_id, %error, "watcher events could not be applied");
            }
        }
    }

    /// Applies the deletions whose grace period is over (D-140).
    async fn apply_pending_deletes(&self, root: &StorageRoot, paths: &[String]) {
        let generation = self.next_generation();
        match self
            .inner
            .indexer
            .apply_pending_deletes(root, paths, generation)
            .await
        {
            Ok(summary) => self.report_changes(root, &summary),
            Err(error) => {
                tracing::warn!(root_id = %root.root_id, %error, "deferred deletions could not be applied");
            }
        }
    }

    /// Applies the changes of one finished operation immediately (D-137, S5-04).
    ///
    /// The synthetic events are read back from disk like watcher events, so a moved entry keeps
    /// its `uid`, tags, colour and pin. Deletions that the watcher path would defer (D-140) are
    /// applied at once because NEXUS itself performed them.
    pub(crate) async fn apply_change(&self, root: &StorageRoot, events: &[FsEvent]) {
        let generation = self.next_generation();
        let mut summary = match self
            .inner
            .indexer
            .apply_events(root, events, generation)
            .await
        {
            Ok(summary) => summary,
            Err(error) => {
                tracing::warn!(root_id = %root.root_id, %error, "an operation change could not be indexed");
                return;
            }
        };
        if !summary.pending_deletes.is_empty() {
            let paths = std::mem::take(&mut summary.pending_deletes);
            match self
                .inner
                .indexer
                .apply_pending_deletes(root, &paths, generation)
                .await
            {
                Ok(applied) => {
                    summary.inserted += applied.inserted;
                    summary.updated += applied.updated;
                    summary.moved += applied.moved;
                    summary.deleted += applied.deleted;
                    summary.errors += applied.errors;
                    summary.content_reconcile |= applied.content_reconcile;
                    summary.files.extend(applied.files);
                    summary.folders.extend(applied.folders);
                    summary.folders.sort();
                    summary.folders.dedup();
                }
                Err(error) => {
                    tracing::warn!(root_id = %root.root_id, %error, "a deletion could not be indexed");
                }
            }
        }
        self.report_changes(root, &summary);
    }

    /// Indexes a copied folder and its whole content right away (S5-10).
    ///
    /// A plain `Created` event makes the parent add the new folder, but not its children. After a
    /// folder copy the Explorer must show the copied content at once, so the whole subtree is read
    /// from disk and compared with the index here.
    pub(crate) async fn reconcile_subtree(&self, root: &StorageRoot, rel_path: &str) {
        let generation = self.next_generation();
        match self
            .inner
            .indexer
            .reconcile_subtree(root, rel_path, generation)
            .await
        {
            Ok(summary) => {
                self.inner.events.send(Event::IndexChanged {
                    root_id: root.root_id,
                    rel_path: rel_path.to_owned(),
                });
                // The files of the copy are new, so their text has to be indexed as well.
                self.content_changed(root, &[], summary.inserted > 0 || summary.updated > 0);
            }
            Err(error) => {
                tracing::warn!(
                    root_id = %root.root_id,
                    rel_path,
                    %error,
                    "a copied folder could not be indexed"
                );
            }
        }
    }

    /// Sends the change events and queues the content work for an applied summary.
    fn report_changes(&self, root: &StorageRoot, summary: &EventSummary) {
        for folder in &summary.folders {
            self.inner.events.send(Event::IndexChanged {
                root_id: root.root_id,
                rel_path: folder.clone(),
            });
        }
        // Only the changed files need a new content run; a compared folder needs a full one
        // because its files are not named (S4-04).
        self.content_changed(root, &summary.files, summary.content_reconcile);
    }

    /// Remembers that a root was scanned completely, so the next start only compares.
    async fn mark_full_scan(&self, root_id: RootId) {
        let now = now_ms();
        let db = self.inner.db.clone();
        let result = db
            .write(async |conn| {
                let Some(mut root) = roots::get(conn, root_id).await? else {
                    return Ok(());
                };
                root.last_full_scan_at = Some(now);
                root.updated_at = now;
                roots::update(conn, &root).await?;
                Ok(())
            })
            .await;
        if let Err(error) = result {
            tracing::warn!(%root_id, %error, "the end of the full scan could not be stored");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::atomic::AtomicBool;

    use nexus_db::repo::roots::{RootKind, StorageRoot};
    use nexus_db::repo::volumes::{self, Volume};
    use nexus_filesystem::{NormalizedPath, PathKey, canonical_dir, volume_for_path};
    use nexus_protocol::Event;

    use super::*;

    struct Setup {
        temp: tempfile::TempDir,
        db: Db,
        dir: std::path::PathBuf,
        root: StorageRoot,
        present: Arc<AtomicBool>,
        service: IndexService,
        events: tokio::sync::broadcast::Receiver<Event>,
    }

    async fn setup() -> Setup {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("root");
        fs::create_dir_all(dir.join("folder")).unwrap();
        fs::write(dir.join(r"folder\a.txt"), "a").unwrap();
        let path = canonical_dir(&NormalizedPath::parse(dir.to_str().unwrap()).unwrap()).unwrap();
        let info = volume_for_path(&path).unwrap();
        let mount = info.mount_points.first().unwrap().clone();
        let rel_path = path
            .as_str()
            .strip_prefix(mount.trim_end_matches('\\'))
            .unwrap_or_default()
            .trim_start_matches('\\')
            .to_owned();
        let db = Db::open(temp.path().join("database").join("nexus.db"))
            .await
            .unwrap();
        db.migrate(
            temp.path().join("backups"),
            nexus_filesystem::natural_sort_key,
        )
        .await
        .unwrap();
        let volume = Volume {
            volume_id: info.volume_id.clone(),
            serial: i64::from(info.serial),
            fs_type: nexus_db::repo::volumes::FsType::Ntfs,
            label: info.label.clone(),
            last_mount_point: Some(mount),
            supports_file_ids: info.supports_file_ids,
            is_removable: false,
            last_seen_at: 1,
        };
        let root = StorageRoot {
            root_id: RootId::new(),
            kind: RootKind::Native,
            display_name: "Test".to_owned(),
            volume_id: info.volume_id.clone(),
            rel_path_key: PathKey::of(&rel_path).as_str().to_owned(),
            rel_path,
            status: nexus_db::repo::roots::RootStatus::Online,
            follow_reparse_points: false,
            index_content: true,
            ai_cloud_allowed: false,
            last_full_scan_at: None,
            created_at: 1,
            updated_at: 1,
        };
        db.write(async |conn| {
            volumes::insert(&mut *conn, &volume).await?;
            roots::insert(&mut *conn, &root).await.unwrap();
            Ok(())
        })
        .await
        .unwrap();

        let present = Arc::new(AtomicBool::new(true));
        let flag = Arc::clone(&present);
        let volumes: VolumeProbe = Arc::new(move |_id| flag.load(Ordering::Relaxed));
        let bus = EventBus::new();
        let events = bus.subscribe();
        let service = IndexService::with_volumes(db.clone(), bus, volumes);
        Setup {
            temp,
            db,
            dir,
            root,
            present,
            service,
            events,
        }
    }

    impl Setup {
        async fn wait_for_scan(&self) {
            for _ in 0..100 {
                if self
                    .service
                    .status(None)
                    .is_some_and(|status| !status.scanning)
                {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            panic!("the scan did not finish");
        }

        async fn next_status(&mut self) -> RootStatus {
            loop {
                if let Ok(Event::RootStatusChanged { status, .. }) = self.events.recv().await {
                    return status;
                }
            }
        }

        async fn count_entries(&self) -> i64 {
            let mut conn = self.db.read().await.unwrap();
            nexus_db::repo::entries::count_root(&mut conn, self.root.root_id)
                .await
                .unwrap()
        }

        /// Fails when a root status event arrives before `wait` elapsed.
        async fn expect_no_status(&mut self, wait: Duration) {
            let deadline = tokio::time::Instant::now() + wait;
            loop {
                match tokio::time::timeout_at(deadline, self.events.recv()).await {
                    Err(_) => return,
                    Ok(Ok(Event::RootStatusChanged { .. })) => {
                        panic!("a root was started again too early")
                    }
                    Ok(Ok(_)) | Ok(Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) => {}
                    Ok(Err(tokio::sync::broadcast::error::RecvError::Closed)) => {
                        panic!("the event stream closed")
                    }
                }
            }
        }

        async fn wait_until_stopped(&self) {
            for _ in 0..200 {
                if !lock(&self.service.inner.roots).contains_key(&self.root.root_id) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("the root task did not end");
        }
    }

    #[test]
    fn the_retry_wait_grows_and_is_capped() {
        assert_eq!(retry_delay(1), Duration::from_secs(10));
        assert_eq!(retry_delay(2), Duration::from_secs(20));
        assert_eq!(retry_delay(3), Duration::from_secs(40));
        assert_eq!(retry_delay(4), Duration::from_secs(80));
        assert_eq!(retry_delay(5), Duration::from_secs(160));
        assert_eq!(retry_delay(6), Duration::from_secs(300));
        assert_eq!(retry_delay(7), Duration::from_secs(300));
    }

    #[tokio::test]
    async fn a_permanently_failing_root_waits_before_the_next_try() {
        let mut setup = setup().await;
        setup.service.ensure_started(setup.root.clone()).await;
        assert_eq!(setup.next_status().await, RootStatus::Scanning);
        assert_eq!(setup.next_status().await, RootStatus::Online);
        setup.wait_for_scan().await;

        // Make the root unreadable after a successful start.
        setup.service.stop_root(setup.root.root_id).await;
        fs::remove_dir_all(&setup.dir).unwrap();

        setup.service.sweep().await;
        assert_eq!(setup.next_status().await, RootStatus::Scanning);
        assert_eq!(setup.next_status().await, RootStatus::Error);
        setup.wait_until_stopped().await;

        // A second sweep right away must not start it again; the wait grows instead.
        setup.service.sweep().await;
        setup.expect_no_status(Duration::from_millis(300)).await;

        setup.service.shutdown().await;
        setup.db.close().await;
        setup.temp.close().unwrap();
    }

    #[tokio::test]
    async fn the_event_loop_ends_when_the_watcher_stops() {
        let setup = setup().await;
        let service = setup.service.clone();
        let root = setup.root.clone();
        let (sender, mut receiver) = mpsc::unbounded_channel::<FsEvent>();
        let (_stop_sender, mut stop) = watch::channel(false);

        let task = tokio::spawn(async move {
            service
                .consume_events(&root, &mut stop, &mut receiver)
                .await
        });
        // Dropping the sender is how a stopped or failed watcher ends its stream.
        drop(sender);

        let ended = tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .expect("the event loop ends with the watcher")
            .expect("the event loop did not panic");
        assert!(ended, "a closed watcher channel counts as an end");

        setup.service.shutdown().await;
        setup.db.close().await;
        setup.temp.close().unwrap();
    }

    #[tokio::test]
    async fn a_watcher_that_ends_at_once_is_not_started_again_before_the_wait() {
        let mut setup = setup().await;
        setup
            .service
            .watcher_ended(setup.root.root_id, Duration::from_millis(5));
        assert_eq!(setup.next_status().await, RootStatus::Error);

        // The monitor would start the root again only after the first retry wait.
        setup.service.sweep().await;
        setup.expect_no_status(Duration::from_millis(300)).await;
        let failures = lock(&setup.service.inner.retries)
            .get(&setup.root.root_id)
            .map(|retry| retry.failures);
        assert_eq!(failures, Some(1));

        setup.service.shutdown().await;
        setup.db.close().await;
        setup.temp.close().unwrap();
    }

    #[tokio::test]
    async fn a_watcher_that_ran_for_a_long_time_restarts_after_the_base_wait() {
        let setup = setup().await;
        let root_id = setup.root.root_id;
        setup
            .service
            .watcher_ended(root_id, Duration::from_millis(5));
        setup.service.watcher_ended(root_id, HEALTHY_WATCH);

        let failures = lock(&setup.service.inner.retries)
            .get(&root_id)
            .map(|retry| retry.failures);
        assert_eq!(
            failures,
            Some(1),
            "a long-running watcher resets the growing wait"
        );

        setup.service.shutdown().await;
        setup.db.close().await;
        setup.temp.close().unwrap();
    }

    #[tokio::test]
    async fn an_unplugged_volume_is_reported_and_keeps_the_entries() {
        let mut setup = setup().await;
        setup.service.ensure_started(setup.root.clone()).await;
        assert_eq!(setup.next_status().await, RootStatus::Scanning);
        assert_eq!(setup.next_status().await, RootStatus::Online);
        setup.wait_for_scan().await;
        let indexed = setup.count_entries().await;
        assert!(indexed >= 3, "root, folder and file are indexed");

        // The drive disappears.
        setup.present.store(false, Ordering::Relaxed);
        setup.service.sweep().await;
        assert_eq!(setup.next_status().await, RootStatus::Offline);
        assert_eq!(
            setup.count_entries().await,
            indexed,
            "entries stay untouched"
        );

        // And comes back.
        setup.present.store(true, Ordering::Relaxed);
        setup.service.sweep().await;
        assert_eq!(setup.next_status().await, RootStatus::Scanning);
        assert_eq!(setup.next_status().await, RootStatus::Online);
        setup.wait_for_scan().await;
        assert_eq!(setup.count_entries().await, indexed);
        assert!(
            Path::new(&setup.dir).exists(),
            "the test folder is still there"
        );

        setup.service.shutdown().await;
        setup.db.close().await;
        setup.temp.close().unwrap();
    }
}
