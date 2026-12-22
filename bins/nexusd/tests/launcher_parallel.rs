//! Several clients that start `nexusd` at the same moment must all end up connected (S8-12).
//!
//! Only one of the spawned processes becomes the server; the others exit because the pipe is
//! already taken. Their clients must connect to the winner instead of reporting an error. This
//! binary contains exactly one test because it sets `NEXUS_DATA_DIR` for the detached children.

#![allow(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod common;

use std::os::windows::io::AsRawHandle;

use common::nexusd_executable;
use nexus_ipc::connect_or_spawn_at;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};

/// Stops the test daemon of one round, also when an assertion fails.
struct Server(String);

impl Drop for Server {
    fn drop(&mut self) {
        let Ok(client) = tokio::net::windows::named_pipe::ClientOptions::new().open(&self.0) else {
            return;
        };
        let mut process_id = 0_u32;
        // SAFETY: the pipe handle is valid for the lifetime of `client`; the process id comes from
        // Windows for the daemon this test started, and the process handle is closed right after.
        unsafe {
            if GetNamedPipeServerProcessId(HANDLE(client.as_raw_handle()), &mut process_id).is_ok()
                && let Ok(process) = OpenProcess(PROCESS_TERMINATE, false, process_id)
            {
                let _ = TerminateProcess(process, 1);
                let _ = CloseHandle(process);
            }
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn clients_that_start_the_daemon_together_all_connect() {
    let exe = nexusd_executable();
    for round in 0..5 {
        let temp = tempfile::tempdir().unwrap();
        let data_dir = temp.path().join("data");
        // SAFETY: this test binary has only one test; no other thread reads the variable.
        unsafe { std::env::set_var("NEXUS_DATA_DIR", &data_dir) };
        let _server = Server(nexus_ipc::pipe_name_for_data_dir(Some(&data_dir)).unwrap());
        let (a, b, c, d) = tokio::join!(
            connect_or_spawn_at(&exe),
            connect_or_spawn_at(&exe),
            connect_or_spawn_at(&exe),
            connect_or_spawn_at(&exe),
        );
        for (index, client) in [a, b, c, d].into_iter().enumerate() {
            if let Err(error) = client {
                panic!("round {round}, client {index}: {error}");
            }
        }
    }
}
