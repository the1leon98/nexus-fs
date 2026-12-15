# nexus-ipc

Transport layer for the NEXUS protocol. The crate knows the protocol (`nexus-protocol`) but not
the core (`nexus-core`). A host connects the two with a small adapter, as required by
`docs/architecture/ARCHITECTURE.md` 3.1.

## Transports

- `InProcessTransport` calls a `Handler` in the current process. It is used in tests and while a
  host runs the core in-process.
- `PipeServer` and `PipeClient` implement the Windows named-pipe transport (S6-01): a protected
  DACL for the current user only, `session.hello` with a host-supplied `PrincipalResolver`,
  length-prefixed JSON-RPC frames (16 MiB limit), `events.subscribe` notifications with a bounded
  per-connection buffer, and server executable verification in the client.

The server receives a `Handler`, a `PrincipalResolver` and an `EventSource`; it never depends on
`nexus-core`. `PipeServer::active_connections()` reports how many clients are currently connected.

## Starting the server on demand

`nexus_ipc::launcher` (also available as `PipeClient::connect_or_spawn()`) tries to connect first.
If no server is listening, it starts `nexusd.exe` next to the current executable detached and
without a console window (`DETACHED_PROCESS | CREATE_NO_WINDOW`), retries five times with backoff
and verifies the server executable on every attempt. The environment, including `NEXUS_DATA_DIR`,
is inherited unchanged. `connect_or_spawn_at(path)` exists for hosts with a different layout and
for integration tests.

## Wiring the core

A host that owns both crates implements `Handler` for its own adapter. This keeps the dependency
direction `host -> nexus-core` and `host -> nexus-ipc` without an edge between the two libraries.

```rust
use std::sync::Arc;

use nexus_core::Core;
use nexus_ipc::{Handler, ResponseFuture};
use nexus_protocol::{Request, RequestContext};

struct CoreHandler(Arc<Core>);

impl Handler for CoreHandler {
    fn handle<'a>(
        &'a self,
        context: &'a RequestContext,
        request: Request,
    ) -> ResponseFuture<'a> {
        Box::pin(self.0.handle(context, request))
    }
}
```

The host then creates one transport per caller:

```rust
use nexus_ipc::InProcessTransport;

let transport = InProcessTransport::new(Arc::new(CoreHandler(core)), context);
```

`bins/nexusd/tests/in_process_roundtrip.rs` contains a complete, executable example of this
pattern.
