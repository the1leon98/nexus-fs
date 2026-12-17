//! In-process measurements through the NEXUS core (TESTING.md 6.3).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext};
use nexus_protocol::{
    ConflictPolicy, Event, FileSort, FilesEditParams, FilesGetMetadataParams, FilesListParams,
    FilesListResult, FilesMoveParams, FilesRenameParams, OperationResultDto, OperationStatusDto,
    OpsUndoParams, PathRef, Request, Response, RootDto, RootId, RootsAddParams,
    SearchContentParams, SearchFilesParams, SearchFilter, SearchSort, SessionId, SortOrder,
    SystemStatusParams,
};
use tokio::sync::broadcast;

use crate::generate;

/// How long a single scan or reconcile may take before the benchmark fails.
const INDEX_TIMEOUT: Duration = Duration::from_secs(600);
/// How long the watcher may take to catch up after the load test.
const WATCH_TIMEOUT: Duration = Duration::from_secs(300);
/// Page size used by `files.list` (the UI uses 500).
const PAGE_SIZE: u32 = 500;
/// Word that the generator writes into every text file (see `generate::content_for`).
const CONTENT_QUERY: &str = "benchmark";
/// Files renamed and moved per measured batch (S5-12).
const OPERATION_BATCH: usize = 100;
/// Size of the text file whose edit with a snapshot and undo is measured (S5-12).
const EDIT_FILE_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, Default)]
pub struct Stats {
    pub runs: usize,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
}

#[derive(Debug, Clone)]
pub struct LoadResult {
    pub files: usize,
    pub create: Duration,
    pub indexed: Duration,
}

#[derive(Debug, Clone)]
pub struct BenchResult {
    pub dataset: String,
    pub files: usize,
    pub folders: usize,
    pub bytes: u64,
    pub runs: usize,
    pub first_index: Duration,
    pub db_bytes: u64,
    pub peak_memory: Option<u64>,
    pub reconcile_unchanged: Duration,
    pub reconcile_changed: Duration,
    pub changed_files: usize,
    pub root_files: u64,
    pub large_folder: bool,
    pub list_first: Stats,
    pub list_last: Stats,
    pub metadata: Stats,
    /// Name search in the root, the target value from TESTING.md 6.1 (S4-03).
    pub search: Stats,
    /// Content search in the root, an additional measurement (S4-10).
    pub content_search: Stats,
    pub incremental: Stats,
    /// One changed file in the root folder, which is the large folder of DS-FLAT (S4-02).
    pub incremental_large: Stats,
    /// Renaming 100 files in one batch (S5-12).
    pub rename_batch: Stats,
    /// Moving 100 files in one batch (S5-12).
    pub move_batch: Stats,
    /// Editing a 1 MiB text file, including its snapshot (S5-12).
    pub edit_snapshot: Stats,
    /// Undoing that edit (S5-12).
    pub undo_edit: Stats,
    pub load: LoadResult,
}

pub fn stats(samples: &[Duration]) -> Stats {
    if samples.is_empty() {
        return Stats::default();
    }
    let mut values: Vec<f64> = samples
        .iter()
        .map(|sample| sample.as_secs_f64() * 1000.0)
        .collect();
    values.sort_by(f64::total_cmp);
    let pick = |fraction: f64| {
        let index = ((values.len() as f64 * fraction).ceil() as usize)
            .saturating_sub(1)
            .min(values.len() - 1);
        values[index]
    };
    Stats {
        runs: values.len(),
        p50_ms: pick(0.50),
        p95_ms: pick(0.95),
        max_ms: values[values.len() - 1],
    }
}

/// Runs every measurement of TESTING.md 6.3 points 1–5 plus the large-folder listing.
pub async fn run(dataset: &Path, runs: usize) -> Result<BenchResult> {
    if runs == 0 {
        bail!("--runs must be at least 1");
    }
    let absolute =
        std::path::absolute(dataset).with_context(|| format!("resolving {}", dataset.display()))?;
    let (files, folders, bytes) = generate::count_entries(&absolute)?;
    if files == 0 {
        bail!("{} contains no files", absolute.display());
    }

    let data_dir = temporary_data_dir()?;
    let context = context();
    let mut core = Core::start(
        CoreConfig::new("0.1.0-bench", &data_dir),
        nexus_core::memory_store(),
    )
    .await?;
    // Content extraction would compete with the measurements and is not part of them.
    core.handle(
        &context,
        Request::SettingsSet(nexus_protocol::SettingsSetParams {
            key: "index.content.enabled".to_owned(),
            value: nexus_protocol::SettingValue::Bool(false),
        }),
    )
    .await?;

    // 1. First index.
    let root = add_root(&core, &context, &absolute).await?;
    let started = Instant::now();
    let (indexed_folders, indexed_files) = wait_until_indexed(&core, &context).await?;
    let first_index = started.elapsed();
    if indexed_files as usize != files {
        bail!("the index contains {indexed_files} files but the dataset has {files}");
    }
    if indexed_folders as usize != folders {
        bail!("the index contains {indexed_folders} folders but the dataset has {folders}");
    }
    let db_bytes = database_bytes(&data_dir);
    let peak_memory = peak_memory_bytes();

    // 2. Reconcile after a restart without changes.
    core.shutdown().await;
    let started = Instant::now();
    core = Core::start(
        CoreConfig::new("0.1.0-bench", &data_dir),
        nexus_core::memory_store(),
    )
    .await?;
    wait_until_indexed(&core, &context).await?;
    let reconcile_unchanged = started.elapsed();

    // 3. Reconcile after 1 % of the files changed outside NEXUS.
    core.shutdown().await;
    let changed_files = modify_one_percent(&absolute)?;
    let started = Instant::now();
    core = Core::start(
        CoreConfig::new("0.1.0-bench", &data_dir),
        nexus_core::memory_store(),
    )
    .await?;
    wait_until_indexed(&core, &context).await?;
    let reconcile_changed = started.elapsed();

    // 4. Target values from TESTING.md 6.1.
    let first_page = list_page(&core, &context, root.root_id, "", None).await?;
    let root_files = first_page.files;
    // Counted before the file operations below add their own text files, so the content index
    // wait below only expects the files that carry the generator's benchmark word.
    let text_files = count_text_files(&absolute)?;
    let list_first = measure_list(&core, &context, root.root_id, "", None, runs).await?;

    let (last_cursor, last_page) = find_last_page(&core, &context, root.root_id).await?;
    let list_last = measure_list(
        &core,
        &context,
        root.root_id,
        "",
        last_cursor.as_deref(),
        runs,
    )
    .await?;

    let metadata = measure_metadata(&core, &context, root.root_id, &first_page, runs).await?;
    let search = measure_search(&core, &context, root.root_id, runs).await?;

    // A small folder for the incremental measurement is created only now: the listing above must
    // measure the dataset as generated, and the folder keeps the watched change small. The one
    // comparison of the large folder that creates it is setup, not part of the measurement.
    let live_dir = absolute.join("live");
    fs::create_dir_all(&live_dir).with_context(|| format!("creating {}", live_dir.display()))?;
    wait_until_folder_indexed(&core, &context, root.root_id, "live").await?;
    let incremental = measure_incremental(&core, &absolute, root.root_id, runs).await?;
    let incremental_large = measure_incremental_large(&core, &absolute, root.root_id, runs).await?;

    // 4b. Content search needs an extracted index. Content extraction stays off for the values
    // above, then one full run builds it; the run is setup, not part of any measured value.
    core.handle(
        &context,
        Request::SettingsSet(nexus_protocol::SettingsSetParams {
            key: "index.content.enabled".to_owned(),
            value: nexus_protocol::SettingValue::Bool(true),
        }),
    )
    .await?;
    core.shutdown().await;
    core = Core::start(
        CoreConfig::new("0.1.0-bench", &data_dir),
        nexus_core::memory_store(),
    )
    .await?;
    wait_until_indexed(&core, &context).await?;
    wait_until_content_indexed(&core, &context, root.root_id, text_files).await?;
    let content_search = measure_content_search(&core, &context, root.root_id, runs).await?;
    // The load test below creates 10,000 empty files; switching content extraction off keeps
    // their extraction out of the watcher measurement and clears the text again.
    core.handle(
        &context,
        Request::SettingsSet(nexus_protocol::SettingsSetParams {
            key: "index.content.enabled".to_owned(),
            value: nexus_protocol::SettingValue::Bool(false),
        }),
    )
    .await?;

    // 4c. File actions (S5-12): rename 100 files, move 100 files, edit 1 MiB with a snapshot and
    // undo that edit. They run after the content index so their scratch files are not extracted.
    let operations = measure_operations(&core, &context, &absolute, root.root_id, runs).await?;

    // 5. Watcher under load: 10,000 new files, then wait until the index is complete.
    let load = measure_load(&core, &context, &absolute, root.root_id).await?;

    let result = BenchResult {
        dataset: absolute.file_name().map_or_else(
            || absolute.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
        files,
        folders,
        bytes,
        runs,
        first_index,
        db_bytes,
        peak_memory,
        reconcile_unchanged,
        reconcile_changed,
        changed_files,
        root_files,
        large_folder: last_page.files >= 100_000 || root_files >= 100_000,
        list_first,
        list_last,
        metadata,
        search,
        content_search,
        incremental,
        incremental_large,
        rename_batch: operations.rename,
        move_batch: operations.moved,
        edit_snapshot: operations.edit,
        undo_edit: operations.undo,
        load,
    };

    core.shutdown().await;
    let _ = fs::remove_dir_all(&data_dir);
    Ok(result)
}

fn context() -> RequestContext {
    RequestContext::new(
        Principal::UserDesktop,
        SessionId::new(),
        ClientInfo::new("nexus-bench", "0.1.0"),
    )
}

fn temporary_data_dir() -> Result<PathBuf> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let dir = std::env::temp_dir().join(format!("nexus-bench-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

async fn add_root(core: &Core, context: &RequestContext, path: &Path) -> Result<RootDto> {
    let path = path
        .to_str()
        .context("the dataset path is not valid Unicode")?
        .to_owned();
    let response = core
        .handle(
            context,
            Request::RootsAdd(RootsAddParams {
                path,
                display_name: Some("bench".to_owned()),
            }),
        )
        .await?;
    match response {
        Response::RootsAdd(root) => Ok(root),
        other => bail!("unexpected response to roots.add: {other:?}"),
    }
}

async fn wait_until_indexed(core: &Core, context: &RequestContext) -> Result<(u64, u64)> {
    let deadline = tokio::time::Instant::now() + INDEX_TIMEOUT;
    loop {
        let response = core
            .handle(context, Request::SystemStatus(SystemStatusParams {}))
            .await?;
        if let Response::SystemStatus(status) = response
            && let Some(index) = status.index
            && !index.scanning
            && index.files > 0
        {
            return Ok((index.folders, index.files));
        }
        if tokio::time::Instant::now() >= deadline {
            bail!("indexing did not finish within {INDEX_TIMEOUT:?}");
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

async fn list_page(
    core: &Core,
    context: &RequestContext,
    root_id: RootId,
    rel_path: &str,
    cursor: Option<&str>,
) -> Result<FilesListResult> {
    let response = core
        .handle(
            context,
            Request::FilesList(FilesListParams {
                root_id,
                rel_path: rel_path.to_owned(),
                sort: FileSort::Name,
                order: SortOrder::Asc,
                filter: nexus_protocol::FileFilter::default(),
                limit: Some(PAGE_SIZE),
                cursor: cursor.map(str::to_owned),
            }),
        )
        .await?;
    match response {
        Response::FilesList(result) => Ok(result),
        other => bail!("unexpected response to files.list: {other:?}"),
    }
}

async fn measure_list(
    core: &Core,
    context: &RequestContext,
    root_id: RootId,
    rel_path: &str,
    cursor: Option<&str>,
    runs: usize,
) -> Result<Stats> {
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let started = Instant::now();
        list_page(core, context, root_id, rel_path, cursor).await?;
        samples.push(started.elapsed());
    }
    Ok(stats(&samples))
}

/// Pages once through the root to find the cursor of its last page.
async fn find_last_page(
    core: &Core,
    context: &RequestContext,
    root_id: RootId,
) -> Result<(Option<String>, FilesListResult)> {
    let mut cursor: Option<String> = None;
    loop {
        let request_cursor = cursor.clone();
        let page = list_page(core, context, root_id, "", request_cursor.as_deref()).await?;
        match page.next_cursor.clone() {
            Some(next) => cursor = Some(next),
            None => return Ok((request_cursor, page)),
        }
    }
}

async fn measure_metadata(
    core: &Core,
    context: &RequestContext,
    root_id: RootId,
    first_page: &FilesListResult,
    runs: usize,
) -> Result<Stats> {
    let Some(entry) = first_page
        .items
        .iter()
        .find(|entry| entry.kind == nexus_protocol::FileKind::File)
    else {
        return Ok(Stats::default());
    };
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let started = Instant::now();
        core.handle(
            context,
            Request::FilesGetMetadata(FilesGetMetadataParams {
                target: PathRef::Root {
                    root_id,
                    rel_path: entry.rel_path.clone(),
                },
                include_hash: false,
            }),
        )
        .await?;
        samples.push(started.elapsed());
    }
    Ok(stats(&samples))
}

/// Measures a name search with a query that matches about a hundred dataset files.
async fn measure_search(
    core: &Core,
    context: &RequestContext,
    root_id: RootId,
    runs: usize,
) -> Result<Stats> {
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let started = Instant::now();
        let response = core
            .handle(
                context,
                Request::SearchFiles(SearchFilesParams {
                    query: "file-0050".to_owned(),
                    root_ids: vec![root_id],
                    filter: SearchFilter::default(),
                    sort: SearchSort::Relevance,
                    order: SortOrder::Asc,
                    limit: Some(200),
                    cursor: None,
                }),
            )
            .await?;
        match response {
            Response::SearchFiles(result) if !result.items.is_empty() => {}
            Response::SearchFiles(_) => bail!("the name search found nothing"),
            other => bail!("unexpected response to search.files: {other:?}"),
        }
        samples.push(started.elapsed());
    }
    Ok(stats(&samples))
}

/// Measures a content search for a word that the generator writes into every text file.
async fn measure_content_search(
    core: &Core,
    context: &RequestContext,
    root_id: RootId,
    runs: usize,
) -> Result<Stats> {
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let started = Instant::now();
        let response = core
            .handle(
                context,
                Request::SearchContent(SearchContentParams {
                    query: CONTENT_QUERY.to_owned(),
                    root_ids: vec![root_id],
                    filter: SearchFilter::default(),
                    limit: Some(200),
                    cursor: None,
                }),
            )
            .await?;
        match response {
            Response::SearchContent(result) if !result.items.is_empty() => {}
            Response::SearchContent(_) => bail!("the content search found nothing"),
            other => bail!("unexpected response to search.content: {other:?}"),
        }
        samples.push(started.elapsed());
    }
    Ok(stats(&samples))
}

/// Waits until the content run has stored the text of every generated text file.
async fn wait_until_content_indexed(
    core: &Core,
    context: &RequestContext,
    root_id: RootId,
    expected: usize,
) -> Result<()> {
    if expected == 0 {
        bail!("the dataset has no text files for the content search");
    }
    let deadline = tokio::time::Instant::now() + INDEX_TIMEOUT;
    loop {
        let found = count_content_hits(core, context, root_id).await?;
        if found >= expected {
            return Ok(());
        }
        if tokio::time::Instant::now() >= deadline {
            bail!(
                "the content index held {found} of {expected} text files after {INDEX_TIMEOUT:?}"
            );
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Pages once through all content hits of the fixed benchmark word.
async fn count_content_hits(
    core: &Core,
    context: &RequestContext,
    root_id: RootId,
) -> Result<usize> {
    let mut cursor: Option<String> = None;
    let mut count = 0_usize;
    for _ in 0..2_000 {
        let response = core
            .handle(
                context,
                Request::SearchContent(SearchContentParams {
                    query: CONTENT_QUERY.to_owned(),
                    root_ids: vec![root_id],
                    filter: SearchFilter::default(),
                    limit: Some(1000),
                    cursor: cursor.clone(),
                }),
            )
            .await?;
        let Response::SearchContent(result) = response else {
            bail!("unexpected response to search.content");
        };
        count += result.items.len();
        match result.next_cursor {
            Some(next) => cursor = Some(next),
            None => return Ok(count),
        }
    }
    bail!("the content search returned more than 2,000 pages");
}

/// Counts the files that the generator filled with the benchmark word.
fn count_text_files(dataset: &Path) -> Result<usize> {
    let mut count = 0_usize;
    let mut stack = vec![dataset.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))? {
            let entry = entry?;
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if file_type.is_file() {
                let text = entry
                    .path()
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| {
                        matches!(
                            extension.to_ascii_lowercase().as_str(),
                            "txt" | "md" | "json" | "csv"
                        )
                    });
                if text {
                    count += 1;
                }
            }
        }
    }
    Ok(count)
}

/// Waits until a new folder is in the index, so its changes are compared as single entries.
async fn wait_until_folder_indexed(
    core: &Core,
    context: &RequestContext,
    root_id: RootId,
    rel_path: &str,
) -> Result<()> {
    let deadline = tokio::time::Instant::now() + INDEX_TIMEOUT;
    loop {
        if let Ok(page) = list_page(core, context, root_id, rel_path, None).await
            && page.index_fresh_at.is_some()
        {
            return Ok(());
        }
        if tokio::time::Instant::now() >= deadline {
            bail!("the folder {rel_path} was not indexed within {INDEX_TIMEOUT:?}");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn measure_incremental(
    core: &Core,
    dataset: &Path,
    root_id: RootId,
    runs: usize,
) -> Result<Stats> {
    let live_dir = dataset.join("live");
    let mut events = core.subscribe();
    let mut samples = Vec::with_capacity(runs);
    for index in 0..runs {
        let path = live_dir.join(format!("bench-live-{index:03}.txt"));
        fs::write(&path, b"live").with_context(|| format!("writing {}", path.display()))?;
        let started = Instant::now();
        wait_for_index_changed(&mut events, root_id, "live").await?;
        samples.push(started.elapsed());
    }
    Ok(stats(&samples))
}

/// One changed file in the root folder of the dataset, which is the large folder of DS-FLAT.
async fn measure_incremental_large(
    core: &Core,
    dataset: &Path,
    root_id: RootId,
    runs: usize,
) -> Result<Stats> {
    let mut events = core.subscribe();
    let mut samples = Vec::with_capacity(runs);
    for index in 0..runs {
        let path = dataset.join(format!("bench-large-{index:03}.txt"));
        fs::write(&path, b"large").with_context(|| format!("writing {}", path.display()))?;
        let started = Instant::now();
        wait_for_index_changed(&mut events, root_id, "").await?;
        samples.push(started.elapsed());
    }
    Ok(stats(&samples))
}

async fn wait_for_index_changed(
    events: &mut broadcast::Receiver<Event>,
    root_id: RootId,
    folder: &str,
) -> Result<()> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        match tokio::time::timeout_at(deadline, events.recv()).await {
            Err(_) => bail!("no index.changed event arrived within 60 s"),
            Ok(Err(broadcast::error::RecvError::Lagged(_))) => {}
            Ok(Err(broadcast::error::RecvError::Closed)) => bail!("the event stream closed"),
            Ok(Ok(Event::IndexChanged {
                root_id: id,
                rel_path,
            })) if id == root_id && rel_path == folder => return Ok(()),
            Ok(Ok(_)) => {}
        }
    }
}

/// Stats of the Sprint-5 file actions.
struct OperationStats {
    rename: Stats,
    moved: Stats,
    edit: Stats,
    undo: Stats,
}

/// Result of the focused rename/move run (BUG-005).
#[derive(Debug, Clone)]
pub struct OperationReport {
    pub dataset: String,
    pub files: usize,
    pub folders: usize,
    pub runs: usize,
    pub batch: usize,
    pub rename: Stats,
    pub moved: Stats,
    /// Durations of the tracing phases, in the order the core runs them.
    pub phases: Vec<(String, Stats)>,
}

/// The phase spans of the core in pipeline order; the report keeps this order even when a span is
/// empty for a run.
const PHASE_ORDER: [&str; 6] = [
    "files.rename",
    "ops.check",
    "ops.write_ahead",
    "ops.fs",
    "ops.audit",
    "index.update",
];

/// Measures only renaming and moving on an existing dataset, with the phase spans of the core.
///
/// This is the before/after measurement of BUG-005: one fresh data folder per run, one full index,
/// then the same scratch folders as [`measure_operations`].
pub async fn run_operations(
    dataset: &Path,
    runs: usize,
    batch: usize,
    phase_samples: impl FnOnce() -> std::collections::BTreeMap<String, Vec<Duration>>,
) -> Result<OperationReport> {
    if runs == 0 {
        bail!("--runs must be at least 1");
    }
    if batch == 0 || batch > 1000 {
        bail!("--batch must be between 1 and 1000");
    }
    let absolute =
        std::path::absolute(dataset).with_context(|| format!("resolving {}", dataset.display()))?;
    let (files, folders, _bytes) = generate::count_entries(&absolute)?;
    if files == 0 {
        bail!("{} contains no files", absolute.display());
    }

    let data_dir = temporary_data_dir()?;
    let context = context();
    let core = Core::start(
        CoreConfig::new("0.1.0-bench", &data_dir),
        nexus_core::memory_store(),
    )
    .await?;
    core.handle(
        &context,
        Request::SettingsSet(nexus_protocol::SettingsSetParams {
            key: "index.content.enabled".to_owned(),
            value: nexus_protocol::SettingValue::Bool(false),
        }),
    )
    .await?;
    let root = add_root(&core, &context, &absolute).await?;
    wait_until_indexed(&core, &context).await?;

    let rename = measure_rename(&core, &context, &absolute, root.root_id, runs, batch).await?;
    let moved = measure_move(&core, &context, &absolute, root.root_id, runs, batch).await?;
    let samples = phase_samples();
    let phases = PHASE_ORDER
        .iter()
        .filter_map(|name| {
            samples
                .get(*name)
                .map(|values| ((*name).to_owned(), stats(values)))
        })
        .collect();

    core.shutdown().await;
    let _ = fs::remove_dir_all(&data_dir);
    Ok(OperationReport {
        dataset: absolute.file_name().map_or_else(
            || absolute.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
        files,
        folders,
        runs,
        batch,
        rename,
        moved,
        phases,
    })
}

/// Measures renaming and moving 100 files, plus editing 1 MiB with a snapshot and undo.
async fn measure_operations(
    core: &Core,
    context: &RequestContext,
    dataset: &Path,
    root_id: RootId,
    runs: usize,
) -> Result<OperationStats> {
    let rename = measure_rename(core, context, dataset, root_id, runs, OPERATION_BATCH).await?;
    let moved = measure_move(core, context, dataset, root_id, runs, OPERATION_BATCH).await?;
    let (edit, undo) = measure_edit_undo(core, context, dataset, root_id, runs).await?;
    Ok(OperationStats {
        rename,
        moved,
        edit,
        undo,
    })
}

/// Renames `batch` files in one measured call each; the run flips between two name schemes.
async fn measure_rename(
    core: &Core,
    context: &RequestContext,
    dataset: &Path,
    root_id: RootId,
    runs: usize,
    batch: usize,
) -> Result<Stats> {
    let dir = dataset.join("ops").join("rename");
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    for index in 0..batch {
        let path = dir.join(format!("rename-{index:03}-a.txt"));
        fs::write(&path, b"rename").with_context(|| format!("writing {}", path.display()))?;
    }
    // Let the watcher settle after the setup so the first sample measures the rename only (BUG-005).
    tokio::time::sleep(Duration::from_millis(500)).await;

    let mut samples = Vec::with_capacity(runs);
    for run in 0..runs {
        let (from, to) = if run.is_multiple_of(2) {
            ("a", "b")
        } else {
            ("b", "a")
        };
        let started = Instant::now();
        for index in 0..batch {
            let rel_path = format!("ops\\rename\\rename-{index:03}-{from}.txt");
            let result = core
                .handle(
                    context,
                    Request::FilesRename(FilesRenameParams {
                        reason: None,
                        target: PathRef::Root { root_id, rel_path },
                        new_name: format!("rename-{index:03}-{to}.txt"),
                        dry_run: false,
                    }),
                )
                .await?;
            operation_result(result, "files.rename")?;
        }
        samples.push(started.elapsed());
    }
    Ok(stats(&samples))
}

/// Moves `batch` files between two folders in one operation per run.
async fn measure_move(
    core: &Core,
    context: &RequestContext,
    dataset: &Path,
    root_id: RootId,
    runs: usize,
    batch: usize,
) -> Result<Stats> {
    let from = dataset.join("ops").join("move-from");
    let to = dataset.join("ops").join("move-to");
    fs::create_dir_all(&from).with_context(|| format!("creating {}", from.display()))?;
    fs::create_dir_all(&to).with_context(|| format!("creating {}", to.display()))?;
    for index in 0..batch {
        let path = from.join(format!("move-{index:03}.txt"));
        fs::write(&path, b"move").with_context(|| format!("writing {}", path.display()))?;
    }
    // Same settle time as for the rename batch (BUG-005).
    tokio::time::sleep(Duration::from_millis(500)).await;

    let mut samples = Vec::with_capacity(runs);
    for run in 0..runs {
        let (source, target) = if run.is_multiple_of(2) {
            ("move-from", "move-to")
        } else {
            ("move-to", "move-from")
        };
        let targets = (0..batch)
            .map(|index| PathRef::Root {
                root_id,
                rel_path: format!("ops\\{source}\\move-{index:03}.txt"),
            })
            .collect();
        let started = Instant::now();
        let result = core
            .handle(
                context,
                Request::FilesMove(FilesMoveParams {
                    reason: None,
                    targets,
                    target_dir: PathRef::Root {
                        root_id,
                        rel_path: format!("ops\\{target}"),
                    },
                    conflict: ConflictPolicy::Fail,
                    confirm_no_snapshot: false,
                    dry_run: false,
                }),
            )
            .await?;
        operation_result(result, "files.move")?;
        samples.push(started.elapsed());
    }
    Ok(stats(&samples))
}

/// Edits a 1 MiB text file (with its snapshot) and undoes that edit once per run.
async fn measure_edit_undo(
    core: &Core,
    context: &RequestContext,
    dataset: &Path,
    root_id: RootId,
    runs: usize,
) -> Result<(Stats, Stats)> {
    let dir = dataset.join("ops").join("edit");
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let name = "notes-1mib.txt";
    let path = dir.join(name);
    fs::write(&path, edit_content(0)).with_context(|| format!("writing {}", path.display()))?;
    let rel_path = format!("ops\\edit\\{name}");

    let mut edit_samples = Vec::with_capacity(runs);
    let mut undo_samples = Vec::with_capacity(runs);
    for run in 0..runs {
        let expected_hash = content_hash(core, context, root_id, &rel_path).await?;
        let started = Instant::now();
        let result = core
            .handle(
                context,
                Request::FilesEdit(FilesEditParams {
                    reason: None,
                    target: PathRef::Root {
                        root_id,
                        rel_path: rel_path.clone(),
                    },
                    expected_hash,
                    edits: Vec::new(),
                    replace_all: Some(edit_content(run + 1)),
                    confirm_no_snapshot: false,
                    dry_run: false,
                }),
            )
            .await?;
        let operation = operation_result(result, "files.edit")?;
        edit_samples.push(started.elapsed());

        let started = Instant::now();
        let result = core
            .handle(
                context,
                Request::OpsUndo(OpsUndoParams {
                    op_id: operation.op_id,
                    dry_run: false,
                    reason: None,
                }),
            )
            .await?;
        operation_result(result, "ops.undo")?;
        undo_samples.push(started.elapsed());
    }
    Ok((stats(&edit_samples), stats(&undo_samples)))
}

/// Content of the edited file: exactly 1 MiB of UTF-8 text that differs per run.
fn edit_content(run: usize) -> String {
    let header = format!("run {run}\n");
    let mut content = String::with_capacity(EDIT_FILE_BYTES);
    content.push_str(&header);
    while content.len() < EDIT_FILE_BYTES {
        content.push('x');
    }
    content.truncate(EDIT_FILE_BYTES);
    content
}

async fn content_hash(
    core: &Core,
    context: &RequestContext,
    root_id: RootId,
    rel_path: &str,
) -> Result<String> {
    let response = core
        .handle(
            context,
            Request::FilesGetMetadata(FilesGetMetadataParams {
                target: PathRef::Root {
                    root_id,
                    rel_path: rel_path.to_owned(),
                },
                include_hash: true,
            }),
        )
        .await?;
    match response {
        Response::FilesGetMetadata(metadata) => metadata
            .content_hash
            .context("the metadata has no content hash"),
        other => bail!("unexpected response to files.get_metadata: {other:?}"),
    }
}

fn operation_result(response: Response, method: &str) -> Result<OperationResultDto> {
    let result = match response {
        Response::FilesEdit(result)
        | Response::FilesRename(result)
        | Response::FilesMove(result)
        | Response::OpsUndo(result) => result,
        other => bail!("unexpected response to {method}: {other:?}"),
    };
    if result.status != OperationStatusDto::Succeeded {
        bail!("{method} ended with status {:?}", result.status);
    }
    Ok(result)
}

async fn measure_load(
    core: &Core,
    context: &RequestContext,
    dataset: &Path,
    root_id: RootId,
) -> Result<LoadResult> {
    const FILES: usize = 10_000;
    let load_dir = dataset.join("load");
    fs::create_dir_all(&load_dir).with_context(|| format!("creating {}", load_dir.display()))?;
    // Let the watcher notice the new folder before the burst starts.
    tokio::time::sleep(Duration::from_millis(500)).await;

    let started = Instant::now();
    for index in 0..FILES {
        let path = load_dir.join(format!("load-{index:05}.txt"));
        fs::write(&path, []).with_context(|| format!("writing {}", path.display()))?;
    }
    let create = started.elapsed();

    let deadline = tokio::time::Instant::now() + WATCH_TIMEOUT;
    loop {
        let (count, from_index) = count_folder(core, context, root_id, "load").await?;
        if from_index && count >= FILES as u64 {
            return Ok(LoadResult {
                files: FILES,
                create,
                indexed: started.elapsed(),
            });
        }
        if tokio::time::Instant::now() >= deadline {
            bail!("the watcher did not index the load test within {WATCH_TIMEOUT:?}");
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Counts the index entries of one folder; `true` when every page came from the index.
async fn count_folder(
    core: &Core,
    context: &RequestContext,
    root_id: RootId,
    rel_path: &str,
) -> Result<(u64, bool)> {
    let mut cursor: Option<String> = None;
    let mut count = 0_u64;
    let mut from_index = true;
    loop {
        let page = list_page(core, context, root_id, rel_path, cursor.as_deref()).await?;
        from_index &= page.index_fresh_at.is_some();
        count += page.items.len() as u64;
        match page.next_cursor {
            Some(next) => cursor = Some(next),
            None => break,
        }
    }
    Ok((count, from_index))
}

fn modify_one_percent(dataset: &Path) -> Result<usize> {
    use std::io::Write;

    let (files, _, _) = generate::count_entries(dataset)?;
    let step = (files / 100).max(1);
    let mut changed = 0_usize;
    let mut seen = 0_usize;
    let mut stack = vec![dataset.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))? {
            let entry = entry?;
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if file_type.is_file() {
                if seen.is_multiple_of(step) {
                    let path = entry.path();
                    let mut file = fs::OpenOptions::new()
                        .append(true)
                        .open(&path)
                        .with_context(|| format!("opening {}", path.display()))?;
                    file.write_all(b"x")
                        .with_context(|| format!("appending to {}", path.display()))?;
                    changed += 1;
                }
                seen += 1;
            }
        }
    }
    Ok(changed)
}

fn database_bytes(data_dir: &Path) -> u64 {
    let database = data_dir.join("database");
    ["nexus.db", "nexus.db-wal", "nexus.db-shm"]
        .iter()
        .filter_map(|name| fs::metadata(database.join(name)).ok())
        .map(|metadata| metadata.len())
        .sum()
}

fn peak_memory_bytes() -> Option<u64> {
    let pid = std::process::id();
    let script = format!("(Get-Process -Id {pid}).PeakWorkingSet64");
    let output = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout).trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_use_nearest_rank_percentiles() {
        let samples: Vec<Duration> = (1..=100).map(Duration::from_millis).collect();
        let stats = stats(&samples);
        assert_eq!(stats.runs, 100);
        assert_eq!(stats.p50_ms, 50.0);
        assert_eq!(stats.p95_ms, 95.0);
        assert_eq!(stats.max_ms, 100.0);
    }

    #[test]
    fn empty_samples_are_zero() {
        assert_eq!(stats(&[]).runs, 0);
    }

    #[tokio::test]
    async fn file_actions_are_measured_on_a_small_folder() {
        let dataset = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        fs::write(dataset.path().join("seed.txt"), "seed").unwrap();
        let core = Core::start(
            CoreConfig::new("0.1.0-bench-test", data.path()),
            nexus_core::memory_store(),
        )
        .await
        .unwrap();
        let context = context();
        let root = add_root(&core, &context, dataset.path()).await.unwrap();

        let rename = measure_rename(&core, &context, dataset.path(), root.root_id, 1, 3)
            .await
            .unwrap();
        assert_eq!(rename.runs, 1);
        let moved = measure_move(&core, &context, dataset.path(), root.root_id, 1, 3)
            .await
            .unwrap();
        assert_eq!(moved.runs, 1);
        let (edit, undo) = measure_edit_undo(&core, &context, dataset.path(), root.root_id, 1)
            .await
            .unwrap();
        assert_eq!(edit.runs, 1);
        assert_eq!(undo.runs, 1);

        core.shutdown().await;
    }
}
