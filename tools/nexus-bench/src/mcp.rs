//! MCP latency benchmark: `nexus-mcp` as a child process talking to `nexusd` over the named
//! pipe, plus a direct pipe roundtrip (S6-10).

use std::fs;
use std::future::Future;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use nexus_protocol::{
    ClientHelloDto, ClientKind, GrantsSetParams, JsonRpcVersion, ProfilesCreateParams, Request,
    Response, RootsAddParams, RpcErrorResponse, RpcId, RpcRequest, SessionHelloParams,
    SystemStatusParams,
};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
use tokio::process::{Child, ChildStdin, ChildStdout};

use crate::generate;
use crate::measure::{Stats, stats};

/// File that `read_file` reads in the root of the dataset.
pub const READ_FILE_NAME: &str = "mcp-4kib.txt";
/// Size of that file in bytes (4 KiB).
pub const READ_FILE_BYTES: usize = 4096;
/// Query used by `search_files`; matches about a hundred files of the generated datasets.
pub const SEARCH_QUERY: &str = "file-0050";
/// Page size used by `list_directory` (the UI uses 500).
pub const LIST_LIMIT: u32 = 500;
/// Agent profile created in the temporary benchmark data folder.
const PROFILE_ID: &str = "bench-agent";
/// Protocol limit for one framed pipe message.
const MAX_MESSAGE_SIZE: u32 = 16 * 1024 * 1024;
/// How long the daemon may take to start and accept connections.
const PIPE_TIMEOUT: Duration = Duration::from_secs(30);
/// How long the first index of the dataset may take.
const INDEX_TIMEOUT: Duration = Duration::from_secs(600);
/// How long one pipe or MCP request may take.
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Measurements of one `nexus-bench mcp` run.
#[derive(Debug, Clone)]
pub struct McpReport {
    pub dataset: String,
    pub files: usize,
    pub folders: usize,
    pub bytes: u64,
    pub runs: usize,
    pub read_file: Stats,
    pub search_files: Stats,
    pub list_directory: Stats,
    pub pipe_roundtrip: Stats,
}

/// Measures `read_file`, `search_files` and `list_directory` through `nexus-mcp` to `nexusd`
/// and a bare `system.status` roundtrip over the named pipe.
///
/// # Errors
/// Returns an error when the binaries cannot be found or started, the daemon or MCP server
/// fails, or a measured tool call returns an error or an unexpected result.
pub async fn run(
    dataset: &Path,
    runs: usize,
    nexusd: Option<&Path>,
    nexus_mcp: Option<&Path>,
) -> Result<McpReport> {
    if runs == 0 {
        bail!("--runs must be at least 1");
    }
    let absolute =
        std::path::absolute(dataset).with_context(|| format!("resolving {}", dataset.display()))?;
    write_read_file(&absolute.join(READ_FILE_NAME))?;
    let (files, folders, bytes) = generate::count_entries(&absolute)?;
    if files == 0 {
        bail!("{} contains no files", absolute.display());
    }

    let data_dir = temporary_data_dir()?;
    let info = DatasetInfo {
        files,
        folders,
        bytes,
    };
    let outcome = run_inner(&absolute, &data_dir, &info, runs, nexusd, nexus_mcp).await;
    cleanup_data_dir(&data_dir).await;
    outcome
}

struct DatasetInfo {
    files: usize,
    folders: usize,
    bytes: u64,
}

async fn run_inner(
    dataset: &Path,
    data_dir: &Path,
    info: &DatasetInfo,
    runs: usize,
    nexusd: Option<&Path>,
    nexus_mcp: Option<&Path>,
) -> Result<McpReport> {
    let nexusd_exe = resolve_binary(nexusd, "nexusd.exe", "--nexusd")?;
    let nexus_mcp_exe = resolve_binary(nexus_mcp, "nexus-mcp.exe", "--nexus-mcp")?;

    let daemon = std::process::Command::new(&nexusd_exe)
        .args(["--idle-seconds", "600"])
        .env("NEXUS_DATA_DIR", data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("starting {}", nexusd_exe.display()))?;
    let _daemon = ProcessGuard { child: daemon };

    let pipe_name = pipe_name_for_data_dir(data_dir)?;
    let mut pipe = PipeConnection::connect(&pipe_name).await?;
    desktop_hello(&mut pipe).await?;

    let root_id = add_root(&mut pipe, dataset).await?;
    create_profile_and_grant(&mut pipe, root_id).await?;
    wait_until_indexed(&mut pipe, info.files).await?;

    let mut mcp = McpSession::spawn(&nexus_mcp_exe, data_dir).await?;
    let read_args = json!({
        "target": { "root_id": root_id, "rel_path": READ_FILE_NAME },
        "max_bytes": READ_FILE_BYTES,
    });
    let search_args = json!({ "query": SEARCH_QUERY, "limit": 200 });
    let list_args = json!({
        "root_id": root_id,
        "rel_path": "",
        "limit": LIST_LIMIT,
    });

    let read_file = measure_mcp_tool(&mut mcp, "read_file", read_args, runs, |payload| {
        let content = payload
            .get("content")
            .and_then(Value::as_str)
            .context("read_file result has no content")?;
        if content.len() != READ_FILE_BYTES {
            bail!(
                "read_file returned {} bytes instead of {READ_FILE_BYTES}",
                content.len()
            );
        }
        Ok(())
    })
    .await?;
    let search_files = measure_mcp_tool(&mut mcp, "search_files", search_args, runs, |payload| {
        let items = payload
            .get("items")
            .and_then(Value::as_array)
            .context("search_files result has no items")?;
        if items.is_empty() {
            bail!("search_files returned no hits");
        }
        Ok(())
    })
    .await?;
    let list_directory = measure_mcp_tool(&mut mcp, "list_directory", list_args, runs, |payload| {
        let items = payload
            .get("items")
            .and_then(Value::as_array)
            .context("list_directory result has no items")?;
        if items.is_empty() {
            bail!("list_directory returned no entries");
        }
        Ok(())
    })
    .await?;
    mcp.shutdown().await;

    let pipe_roundtrip = measure_pipe(&mut pipe, runs).await?;

    Ok(McpReport {
        dataset: dataset.file_name().map_or_else(
            || dataset.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
        files: info.files,
        folders: info.folders,
        bytes: info.bytes,
        runs,
        read_file,
        search_files,
        list_directory,
        pipe_roundtrip,
    })
}

fn write_read_file(path: &Path) -> Result<()> {
    let mut content = String::with_capacity(READ_FILE_BYTES);
    while content.len() < READ_FILE_BYTES {
        content.push('a');
    }
    content.truncate(READ_FILE_BYTES);
    fs::write(path, content.as_bytes()).with_context(|| format!("writing {}", path.display()))
}

fn resolve_binary(explicit: Option<&Path>, name: &str, option: &str) -> Result<PathBuf> {
    if let Some(path) = explicit {
        if !path.is_file() {
            bail!("{option} points to {}, which is not a file", path.display());
        }
        return Ok(path.to_path_buf());
    }
    let current = std::env::current_exe().context("determining the path of nexus-bench")?;
    for directory in current.ancestors().skip(1) {
        let candidate = directory.join(name);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    bail!(
        "{name} was not found next to {}; build it with `cargo build --release -p nexusd -p nexus-mcp` or pass {option}",
        current.display()
    )
}

struct ProcessGuard {
    child: std::process::Child,
}

impl Drop for ProcessGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn temporary_data_dir() -> Result<PathBuf> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let dir = std::env::temp_dir().join(format!("nexus-bench-mcp-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

async fn cleanup_data_dir(data_dir: &Path) {
    for _ in 0..5 {
        if fs::remove_dir_all(data_dir).is_ok() || !data_dir.exists() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn current_user_sid() -> Result<String> {
    let output = std::process::Command::new("whoami")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .context("running whoami to read the current user SID")?;
    if !output.status.success() {
        bail!("whoami failed with status {}", output.status);
    }
    parse_whoami_sid(&String::from_utf8_lossy(&output.stdout))
}

fn parse_whoami_sid(text: &str) -> Result<String> {
    for line in text.lines() {
        if let Some(sid) = line
            .split(',')
            .nth(1)
            .map(|part| part.trim().trim_matches('"'))
            && sid.starts_with("S-1-")
        {
            return Ok(sid.to_owned());
        }
    }
    bail!("could not read the current user SID from whoami")
}

fn pipe_name_for_data_dir(data_dir: &Path) -> Result<String> {
    let sid = current_user_sid()?;
    let normalized = normalize_windows_path(data_dir)?;
    let hash = blake3::hash(normalized.as_bytes()).to_hex().to_string();
    let short = hash
        .get(..16)
        .context("the blake3 hex digest is shorter than 16 characters")?;
    Ok(format!(r"\\.\pipe\nexus-v1-{sid}-{short}"))
}

/// Same lexical normalization as `nexus-ipc::security` for the data-folder hash.
fn normalize_windows_path(path: &Path) -> Result<String> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .context("reading the current directory")?
            .join(path)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    let mut text = normalized.to_string_lossy().replace('/', "\\");
    if let Some(stripped) = text.strip_prefix(r"\\?\") {
        text = stripped.to_owned();
    }
    while text.len() > 3 && text.ends_with('\\') {
        text.pop();
    }
    Ok(text.to_lowercase())
}

struct PipeConnection {
    pipe: NamedPipeClient,
    next_id: u64,
}

impl PipeConnection {
    async fn connect(pipe_name: &str) -> Result<Self> {
        let deadline = tokio::time::Instant::now() + PIPE_TIMEOUT;
        loop {
            match ClientOptions::new().open(pipe_name) {
                Ok(pipe) => {
                    return Ok(Self { pipe, next_id: 1 });
                }
                Err(error) => {
                    if tokio::time::Instant::now() >= deadline {
                        bail!("could not open named pipe {pipe_name}: {error}");
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    async fn call(&mut self, request: Request) -> Result<Response> {
        let method = request.method_name();
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let rpc = RpcRequest {
            jsonrpc: JsonRpcVersion::V2,
            id: RpcId::Number(id),
            request,
        };
        let payload = serde_json::to_vec(&rpc).context("serializing a pipe request")?;
        let length = u32::try_from(payload.len()).context("the pipe request is too long")?;
        if length > MAX_MESSAGE_SIZE {
            bail!("the pipe request exceeds the {MAX_MESSAGE_SIZE}-byte limit");
        }

        let write = async {
            self.pipe.write_all(&length.to_le_bytes()).await?;
            self.pipe.write_all(&payload).await?;
            self.pipe.flush().await
        };
        timeout_call(write, "writing a pipe request").await?;

        let mut header = [0_u8; 4];
        timeout_call(self.pipe.read_exact(&mut header), "reading a pipe header").await?;
        let response_length = u32::from_le_bytes(header);
        if response_length > MAX_MESSAGE_SIZE {
            bail!("the pipe response exceeds the {MAX_MESSAGE_SIZE}-byte limit");
        }
        let mut body = vec![0_u8; response_length as usize];
        timeout_call(self.pipe.read_exact(&mut body), "reading a pipe response").await?;
        let value: Value =
            serde_json::from_slice(&body).context("the pipe response is not valid JSON")?;
        response_from_value(method, &value)
    }
}

async fn timeout_call<F, T>(future: F, action: &str) -> Result<T>
where
    F: Future<Output = std::io::Result<T>>,
{
    tokio::time::timeout(CALL_TIMEOUT, future)
        .await
        .with_context(|| format!("timed out while {action}"))?
        .with_context(|| format!("failed while {action}"))
}

fn response_from_value(method: &str, value: &Value) -> Result<Response> {
    if value.get("error").is_some() {
        let parsed: RpcErrorResponse =
            serde_json::from_value(value.clone()).context("parsing a pipe error response")?;
        let code = parsed.error.data.as_ref().map_or_else(
            || "unknown".to_owned(),
            |data| format!("{:?}", data.nexus_code),
        );
        bail!("{method} failed with {code}: {}", parsed.error.message);
    }
    let result = value
        .get("result")
        .cloned()
        .with_context(|| format!("the response to {method} has neither result nor error"))?;
    let tagged = json!({ "method": method, "result": result });
    serde_json::from_value(tagged).with_context(|| format!("unexpected response to {method}"))
}

async fn desktop_hello(pipe: &mut PipeConnection) -> Result<()> {
    let response = pipe
        .call(Request::SessionHello(SessionHelloParams {
            protocol_version: nexus_protocol::protocol_version_string(),
            client: ClientHelloDto {
                kind: ClientKind::Desktop,
                name: "nexus-bench".to_owned(),
                version: env!("CARGO_PKG_VERSION").to_owned(),
                display: None,
            },
            agent_profile: None,
        }))
        .await?;
    match response {
        Response::SessionHello(result) if result.principal == "user:desktop" => Ok(()),
        Response::SessionHello(result) => {
            bail!(
                "session.hello resolved the principal to {}",
                result.principal
            )
        }
        other => bail!("unexpected response to session.hello: {other:?}"),
    }
}

async fn add_root(pipe: &mut PipeConnection, dataset: &Path) -> Result<nexus_protocol::RootId> {
    let path = dataset
        .to_str()
        .context("the dataset path is not valid Unicode")?
        .to_owned();
    let response = pipe
        .call(Request::RootsAdd(RootsAddParams {
            path,
            display_name: Some("bench".to_owned()),
        }))
        .await?;
    match response {
        Response::RootsAdd(root) => Ok(root.root_id),
        other => bail!("unexpected response to roots.add: {other:?}"),
    }
}

async fn create_profile_and_grant(
    pipe: &mut PipeConnection,
    root_id: nexus_protocol::RootId,
) -> Result<()> {
    let response = pipe
        .call(Request::ProfilesCreate(ProfilesCreateParams {
            profile_id: PROFILE_ID.to_owned(),
            display_name: "Benchmark agent".to_owned(),
            enabled: None,
            rate_limit_per_min: Some(1_000_000),
            max_read_bytes: None,
        }))
        .await?;
    if !matches!(response, Response::ProfilesCreate(_)) {
        bail!("unexpected response to profiles.create: {response:?}");
    }
    let response = pipe
        .call(Request::GrantsSet(GrantsSetParams {
            profile_id: PROFILE_ID.to_owned(),
            root_id,
            assign_root: true,
            permission: None,
            mode: None,
        }))
        .await?;
    if !matches!(response, Response::GrantsSet(_)) {
        bail!("unexpected response to grants.set: {response:?}");
    }
    Ok(())
}

async fn wait_until_indexed(pipe: &mut PipeConnection, expected_files: usize) -> Result<()> {
    let deadline = tokio::time::Instant::now() + INDEX_TIMEOUT;
    loop {
        let response = pipe
            .call(Request::SystemStatus(SystemStatusParams {}))
            .await?;
        if let Response::SystemStatus(status) = response
            && let Some(index) = status.index
            && !index.scanning
            && index.files >= expected_files as u64
        {
            return Ok(());
        }
        if tokio::time::Instant::now() >= deadline {
            bail!("the index did not finish within {INDEX_TIMEOUT:?}");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

struct McpSession {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl McpSession {
    async fn spawn(exe: &Path, data_dir: &Path) -> Result<Self> {
        let mut child = tokio::process::Command::new(exe)
            .args(["--profile", PROFILE_ID])
            .env("NEXUS_DATA_DIR", data_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("starting {}", exe.display()))?;
        let stdin = child.stdin.take().context("nexus-mcp has no stdin")?;
        let stdout = child.stdout.take().context("nexus-mcp has no stdout")?;
        let mut session = Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            next_id: 1,
        };
        session.initialize().await?;
        Ok(session)
    }

    async fn send(&mut self, message: &Value) -> Result<()> {
        let line = serde_json::to_string(message).context("serializing an MCP message")?;
        let write = async {
            self.stdin.write_all(line.as_bytes()).await?;
            self.stdin.write_all(b"\n").await?;
            self.stdin.flush().await
        };
        timeout_call(write, "writing to nexus-mcp").await
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.send(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))
        .await?;
        loop {
            let mut line = String::new();
            let read = tokio::time::timeout(CALL_TIMEOUT, self.stdout.read_line(&mut line))
                .await
                .context("MCP response timed out")?
                .context("reading an MCP response")?;
            if read == 0 {
                bail!("nexus-mcp closed stdout");
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let value: Value = serde_json::from_str(trimmed)
                .with_context(|| format!("invalid JSON from nexus-mcp: {trimmed}"))?;
            if value.get("id").and_then(Value::as_u64) == Some(id) {
                return Ok(value);
            }
        }
    }

    async fn initialize(&mut self) -> Result<()> {
        let response = self
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": { "name": "nexus-bench", "version": env!("CARGO_PKG_VERSION") },
                }),
            )
            .await?;
        if response.get("result").is_none() {
            bail!("MCP initialize failed: {response}");
        }
        self.send(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
        }))
        .await
    }

    async fn call_tool(&mut self, name: &str, arguments: Value) -> Result<Value> {
        self.request(
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        )
        .await
    }

    async fn shutdown(&mut self) {
        let _ = self.child.start_kill();
        let _ = self.child.wait().await;
    }
}

fn tool_payload(response: &Value) -> Result<Value> {
    if let Some(error) = response.get("error") {
        bail!("MCP protocol error: {error}");
    }
    let result = response
        .get("result")
        .context("the MCP response has no result")?;
    let is_error = result
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let text = result
        .pointer("/content/0/text")
        .and_then(Value::as_str)
        .context("the MCP tool result has no text content")?;
    let payload: Value = serde_json::from_str(text)
        .with_context(|| format!("the MCP tool result is not JSON: {text}"))?;
    if is_error {
        bail!("the MCP tool returned an error: {payload}");
    }
    Ok(payload)
}

async fn measure_mcp_tool<F>(
    session: &mut McpSession,
    tool: &str,
    arguments: Value,
    runs: usize,
    validate: F,
) -> Result<Stats>
where
    F: Fn(&Value) -> Result<()>,
{
    // One warm-up call, also checking that the result has the expected shape before timing.
    let warm_response = session.call_tool(tool, arguments.clone()).await?;
    validate(&tool_payload(&warm_response)?)?;

    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let arguments = arguments.clone();
        let started = Instant::now();
        let response = session.call_tool(tool, arguments).await?;
        validate(&tool_payload(&response)?)?;
        samples.push(started.elapsed());
    }
    Ok(stats(&samples))
}

async fn measure_pipe(pipe: &mut PipeConnection, runs: usize) -> Result<Stats> {
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let started = Instant::now();
        let response = pipe
            .call(Request::SystemStatus(SystemStatusParams {}))
            .await?;
        if !matches!(response, Response::SystemStatus(_)) {
            bail!("unexpected response to system.status: {response:?}");
        }
        samples.push(started.elapsed());
    }
    Ok(stats(&samples))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoami_sid_is_read_from_the_second_csv_field() {
        let sid = parse_whoami_sid("\"PC\\\\user\",\"S-1-5-21-1-2-3-1001\"\r\n").unwrap();
        assert_eq!(sid, "S-1-5-21-1-2-3-1001");
        assert!(parse_whoami_sid("no sid here").is_err());
    }

    #[test]
    fn data_folder_hash_ignores_case_and_trailing_separator() {
        let path = std::env::temp_dir().join("Nexus-Bench-Pipe-Hash");
        let upper = PathBuf::from(path.to_string_lossy().to_uppercase());
        let with_separator = PathBuf::from(format!("{}\\", path.display()));
        assert_eq!(
            normalize_windows_path(&path).unwrap(),
            normalize_windows_path(&upper).unwrap()
        );
        assert_eq!(
            normalize_windows_path(&path).unwrap(),
            normalize_windows_path(&with_separator).unwrap()
        );
    }

    #[test]
    fn pipe_error_response_becomes_an_error_with_the_code() {
        let value = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "error": {
                "code": -32000,
                "message": "denied",
                "data": { "nexus_code": "PERMISSION_DENIED", "retryable": false }
            }
        });
        let error = response_from_value("files.list", &value).unwrap_err();
        let text = error.to_string();
        assert!(text.contains("files.list"), "{text}");
        assert!(text.contains("PermissionDenied"), "{text}");
        assert!(text.contains("denied"), "{text}");
    }

    #[test]
    fn response_payload_is_typed_by_the_request_method() {
        let value = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": {
                "server_version": "0.1.0",
                "protocol_version": "1.0",
                "uptime_ms": 5,
                "roots_online": 0,
                "roots_total": 0
            }
        });
        let response = response_from_value("system.status", &value).unwrap();
        assert!(matches!(response, Response::SystemStatus(_)));
    }

    #[test]
    fn tool_payload_extracts_json_and_rejects_tool_errors() {
        let ok = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "result": {
                "content": [{ "type": "text", "text": "{\"items\":[{\"name\":\"a\"}]}" }],
                "isError": false
            }
        });
        let payload = tool_payload(&ok).unwrap();
        assert_eq!(payload["items"].as_array().map(Vec::len), Some(1));

        let failed = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "result": {
                "content": [{ "type": "text", "text": "{\"error\":{\"code\":\"CONFLICT\"}}" }],
                "isError": true
            }
        });
        assert!(tool_payload(&failed).is_err());
    }

    #[tokio::test]
    async fn mcp_benchmark_measures_a_small_folder() {
        let dataset = tempfile::tempdir().unwrap();
        fs::write(dataset.path().join("file-0050.txt"), "seed").unwrap();
        let report = run(dataset.path(), 1, None, None).await.unwrap();
        assert_eq!(report.runs, 1);
        assert_eq!(report.files, 2);
        assert_eq!(report.read_file.runs, 1);
        assert_eq!(report.search_files.runs, 1);
        assert_eq!(report.list_directory.runs, 1);
        assert_eq!(report.pipe_roundtrip.runs, 1);
        assert!(report.read_file.max_ms > 0.0);
        assert!(report.pipe_roundtrip.max_ms > 0.0);
    }
}
