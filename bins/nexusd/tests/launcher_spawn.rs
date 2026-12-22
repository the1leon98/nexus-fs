//! Start-on-demand test for the `nexus-ipc` launcher against the real `nexusd` binary (S6-02).
//!
//! This binary contains exactly one test because it sets the process environment variable
//! `NEXUS_DATA_DIR`, which the detached child inherits.

#![allow(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod common;

use std::ffi::OsString;
use std::os::windows::io::AsRawHandle;
use std::time::Duration;

use common::{nexusd_executable, system_status};
use nexus_ipc::nexus_protocol::{
    ClientKind, Request, Response, SettingValue, SettingsGetParams, SettingsSetParams,
};
use nexus_ipc::{PipeClient, Transport};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};

struct EnvGuard {
    previous: Option<OsString>,
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        // SAFETY: this test binary has only one test and no other code reads or writes the
        // variable while the guard is active.
        unsafe {
            match &self.previous {
                Some(value) => std::env::set_var("NEXUS_DATA_DIR", value),
                None => std::env::remove_var("NEXUS_DATA_DIR"),
            }
        }
    }
}

struct ServerProcess(u32);

impl ServerProcess {
    fn terminate(&self) {
        // SAFETY: the process id was returned by Windows for the connected pipe server and the
        // handle is closed right after terminating the test daemon.
        unsafe {
            if let Ok(process) = OpenProcess(PROCESS_TERMINATE, false, self.0) {
                let _ = TerminateProcess(process, 1);
                let _ = CloseHandle(process);
            }
        }
    }
}

impl Drop for ServerProcess {
    fn drop(&mut self) {
        self.terminate();
    }
}

fn pipe_server_pid(pipe_name: &str) -> u32 {
    // Right after a connect the daemon may still be creating the next pipe instance. Windows then
    // reports ERROR_PIPE_BUSY, and a client waits and tries again, like `PipeClient` does.
    const ERROR_PIPE_BUSY: i32 = 231;
    let mut attempts = 0;
    let client = loop {
        match tokio::net::windows::named_pipe::ClientOptions::new().open(pipe_name) {
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY) && attempts < 100 => {
                attempts += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            result => break result.expect("open pipe to read the server process id"),
        }
    };
    let mut process_id = 0_u32;
    // SAFETY: the pipe handle is valid for the lifetime of `client`.
    unsafe {
        GetNamedPipeServerProcessId(HANDLE(client.as_raw_handle()), &mut process_id)
            .expect("named-pipe server process id");
    }
    process_id
}

#[tokio::test(flavor = "current_thread")]
async fn launcher_starts_nexusd_on_demand_and_inherits_data_dir() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let previous = std::env::var_os("NEXUS_DATA_DIR");
    let _guard = EnvGuard { previous };
    // SAFETY: this test binary has only one test; no other thread reads the variable.
    unsafe { std::env::set_var("NEXUS_DATA_DIR", &data_dir) };

    let exe = nexusd_executable();
    let client = match tokio::time::timeout(
        Duration::from_secs(15),
        nexus_ipc::connect_or_spawn_at(&exe),
    )
    .await
    {
        Ok(Ok(client)) => client,
        Ok(Err(error)) => panic!("launcher could not start nexusd: {error}"),
        Err(_) => panic!("launcher did not finish within 15 seconds"),
    };
    let pipe_name = nexus_ipc::pipe_name_for_data_dir(Some(&data_dir)).unwrap();
    let _server = ServerProcess(pipe_server_pid(&pipe_name));

    let hello = common::session_hello(&client, ClientKind::Cli, None)
        .await
        .expect("session.hello succeeds");
    assert_eq!(hello.principal, "user:cli");
    assert!(system_status(&client).await.is_ok());

    // The detached child must have inherited NEXUS_DATA_DIR: the database exists there and the
    // core reads the same data folder.
    assert!(data_dir.join("database").join("nexus.db").is_file());
    client
        .call(Request::SettingsSet(SettingsSetParams {
            key: "user.display_name".to_owned(),
            value: SettingValue::Text("Launcher Test".to_owned()),
        }))
        .await
        .expect("settings.set reaches the spawned daemon");
    let response = client
        .call(Request::SettingsGet(SettingsGetParams {
            keys: Some(vec!["user.display_name".to_owned()]),
        }))
        .await
        .expect("settings.get reaches the spawned daemon");
    match response {
        Response::SettingsGet(result) => assert_eq!(
            result.settings[0].value,
            SettingValue::Text("Launcher Test".to_owned())
        ),
        other => panic!("wrong response: {other:?}"),
    }

    // A second call connects to the same running daemon without starting another one.
    let second = PipeClient::connect_to(&pipe_name, &exe)
        .await
        .expect("client connects to the started daemon");
    let hello = common::session_hello(&second, ClientKind::Desktop, None)
        .await
        .expect("second session.hello succeeds");
    assert_eq!(hello.principal, "user:desktop");
    drop(second);

    // The log folder is created in the inherited data folder as well.
    let logs_dir = data_dir.join("logs");
    assert!(
        std::fs::read_dir(&logs_dir)
            .expect("logs folder exists")
            .next()
            .is_some(),
        "the daemon must create a log file in the inherited data folder"
    );
}
