# nexus-ipc

Transport layer for the NEXUS protocol. The crate knows the protocol (`nexus-protocol`) but not
the core (`nexus-core`). A host connects the two with a small adapter, as required by
`docs/architecture/ARCHITECTURE.md` 3.1.

## Current transports

- `InProcessTransport` calls a `Handler` in the current process. It is used while the core runs
  inside the desktop application (Sprint 1-5).
- A Windows named-pipe transport is added in Sprint 6 and implements the same `Transport` trait.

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
        let response = self.0.handle(context, request);
        Box::pin(std::future::ready(response))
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
