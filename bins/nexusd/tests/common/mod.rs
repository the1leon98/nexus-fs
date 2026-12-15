//! Helpers shared by the `nexusd` lifecycle integration tests.

#![allow(dead_code)]
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use nexus_ipc::nexus_protocol::{
    ClientHelloDto, ClientKind, NexusError, Request, Response, SessionHelloParams,
    SessionHelloResult, SystemStatusParams,
};
use nexus_ipc::{PipeClient, Transport};

pub fn nexusd_executable() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_nexusd"))
}

pub struct Daemon {
    pub child: Child,
    pub data_dir: PathBuf,
    pub exe: PathBuf,
    pub pipe_name: String,
}

impl Daemon {
    pub fn spawn(data_dir: &Path, idle_seconds: u64) -> Self {
        let exe = nexusd_executable();
        let pipe_name = nexus_ipc::pipe_name_for_data_dir(Some(data_dir)).expect("pipe name");
        let child = Command::new(&exe)
            .args(["--idle-seconds", &idle_seconds.to_string()])
            .env("NEXUS_DATA_DIR", data_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn nexusd");
        Self {
            child,
            data_dir: data_dir.to_path_buf(),
            exe,
            pipe_name,
        }
    }

    pub async fn connect(&mut self) -> PipeClient {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(status) = self.child.try_wait().expect("poll nexusd") {
                panic!("nexusd exited before accepting a connection: {status:?}");
            }
            match PipeClient::connect_to(&self.pipe_name, &self.exe).await {
                Ok(client) => return client,
                Err(error) => {
                    if Instant::now() >= deadline {
                        panic!("could not connect to nexusd: {error}");
                    }
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
            }
        }
    }

    pub async fn connect_ready(
        &mut self,
        kind: ClientKind,
        profile: Option<&str>,
    ) -> (PipeClient, SessionHelloResult) {
        let client = self.connect().await;
        let hello = session_hello(&client, kind, profile)
            .await
            .expect("session.hello succeeds");
        // A request waits for the end of the core start; this ensures the daemon is ready.
        system_status(&client).await.expect("daemon is ready");
        (client, hello)
    }

    pub async fn wait_for_exit(&mut self, limit: Duration) -> std::process::ExitStatus {
        let deadline = Instant::now() + limit;
        loop {
            if let Some(status) = self.child.try_wait().expect("poll nexusd") {
                return status;
            }
            if Instant::now() >= deadline {
                panic!("nexusd did not exit within {limit:?}");
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    pub fn is_running(&mut self) -> bool {
        self.child.try_wait().expect("poll nexusd").is_none()
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

pub async fn session_hello(
    client: &PipeClient,
    kind: ClientKind,
    profile: Option<&str>,
) -> Result<SessionHelloResult, NexusError> {
    let name = match kind {
        ClientKind::Desktop => "nexus-desktop",
        ClientKind::Cli => "nexus-cli",
        ClientKind::Mcp => "nexus-mcp",
    };
    let response = client
        .call(Request::SessionHello(SessionHelloParams {
            protocol_version: "1.0".to_owned(),
            client: ClientHelloDto {
                kind,
                name: name.to_owned(),
                version: "0.0.0-test".to_owned(),
                display: None,
            },
            agent_profile: profile.map(str::to_owned),
        }))
        .await?;
    match response {
        Response::SessionHello(result) => Ok(result),
        other => panic!("unexpected response: {other:?}"),
    }
}

pub async fn system_status(client: &PipeClient) -> Result<Response, NexusError> {
    client
        .call(Request::SystemStatus(SystemStatusParams {}))
        .await
}

pub fn read_logs(data_dir: &Path) -> String {
    let logs_dir = data_dir.join("logs");
    let Ok(entries) = std::fs::read_dir(&logs_dir) else {
        return String::new();
    };
    let mut text = String::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && let Ok(content) = std::fs::read_to_string(&path)
        {
            text.push_str(&content);
        }
    }
    text
}
