# Connect an agent to NEXUS FS

This guide connects an MCP client (Claude Desktop, Claude Code or any other stdio MCP client) to
NEXUS FS. It is written for people who have never used a terminal **and** for AI agents that follow
it step by step.

You do not need an API key or a token. `nexus-mcp` runs as a child process of your MCP client and
talks to `nexusd` over a local Windows named pipe that only your Windows user account can open. The
connection is local only: there is no HTTP transport and no OAuth.

## How the pieces fit together

```text
MCP client (Claude Desktop, Claude Code, …)
   │  MCP over stdio (stdin/stdout)
   ▼
nexus-mcp.exe --profile <profile_id>
   │  NEXUS protocol over a per-user named pipe
   ▼
nexusd.exe  ──  NEXUS core (permissions, approvals, audit, index)
   ▲
NEXUS Desktop  (human approves changes in Activity)
```

- `nexus-mcp.exe` is the MCP server. It exposes 13 typed tools and never touches the file system itself.
- `nexusd.exe` is the background service. It derives the principal `agent:<profile_id>` from the
  profile name and enforces every permission and approval.
- `nexusd.exe` starts automatically when no service is running, provided it sits **next to**
  `nexus-mcp.exe` in the same folder.

## What the permissions protect against

The permissions, approvals and the protection list apply to everything an agent does **through the NEXUS tools**.
They are not a sandbox. An agent or MCP client that can also run shell commands or start programs under your Windows
account can reach your files without NEXUS, and it could connect to the service as if it were the desktop app.

- Do not give an agent you do not trust a shell or another file tool next to NEXUS.
- To limit an agent to NEXUS, turn off its own shell and file tools in the MCP client.

## Before you start

1. You need Windows 11 and NEXUS Desktop running with at least one storage area (a folder added to
   NEXUS).
2. You need `nexus-mcp.exe` and `nexusd.exe` from the same build. The installer places both in
   `%LOCALAPPDATA%\NEXUS FS` next to `nexus-desktop.exe` and `nexus.exe` (see
   [Installing NEXUS FS](../install.md)). The examples below use
   `C:\Users\YOUR_NAME\AppData\Local\NEXUS FS\nexus-mcp.exe`.

   If you work from a source checkout instead, build the programs once and put their folder into
   your MCP configuration instead of the installed path:

   ```powershell
   cd C:\path\to\nexus-fs
   . .\scripts\dev-env.ps1
   cargo build --release -p nexus-mcp -p nexusd
   ```

   Build and start NEXUS Desktop if it is not built yet:

   ```powershell
   cd C:\path\to\nexus-fs\apps\desktop
   npm install
   npm run tauri build -- --debug
   & "$env:LOCALAPPDATA\NEXUS_dev\target\debug\nexus-desktop.exe"
   ```

   With `dev-env.ps1` loaded, the Rust executables are in
   `%LOCALAPPDATA%\NEXUS_dev\target\release` (`nexus-mcp.exe`, `nexusd.exe`) and the debug desktop
   app is in `%LOCALAPPDATA%\NEXUS_dev\target\debug\nexus-desktop.exe`. Without `dev-env.ps1` they
   are under `target\release` and `target\debug` inside the repository. Keep `nexus-mcp.exe` and
   `nexusd.exe` in the same folder.

3. Use the **same data folder** for NEXUS Desktop, `nexusd` and the MCP client. By default that is
   `%LOCALAPPDATA%\NEXUS`. If you set `NEXUS_DATA_DIR`, set it to the same absolute folder in the
   environment of the MCP client as well (shown below). Each data folder has its own named pipe, so
   a client with a different data folder will not see the profiles of your desktop app.
4. Open NEXUS Desktop normally **once before** you start the agent. When NEXUS FS has never been
   opened and the agent is started from a packaged app (for example a Store app), Windows can
   redirect the new data folder into that app's package folder. `nexus-mcp` therefore never creates
   the data folder, and `nexusd` refuses a redirected one instead of using a second database. Open
   NEXUS FS normally once so the real data folder exists, then restart the agent.

> **Placeholders:** replace `YOUR_NAME` with your Windows user name, `YOUR_PROFILE_ID` with the
> agent ID you create in step 1, and paths like `C:\NEXUS-Agent-Test` with your own folders. In JSON
> every backslash must be doubled (`\\`).

## Step 1 – Create an agent profile in NEXUS Desktop

An agent profile is the identity the agent uses. It is not a password or a token.

1. Start NEXUS Desktop.
2. Add a storage area if you do not have one: click the **+** button with the tooltip
   **Add storage area** in the Workspace sidebar and choose a folder, for example
   `C:\NEXUS-Agent-Test`. Create a small text file in that folder, for example `hello.txt` with the
   content `Hello from NEXUS FS`.
3. Open **Settings** in the left icon rail and select **AI agents**.
4. Click **New agent**.
5. Fill in the form:
   - **Agent ID:** a slug of 2 to 40 characters using lowercase letters, digits and hyphens, for
     example `coding-agent`. This is exactly the value for `--profile` later.
   - **Display name:** a name shown in NEXUS, 1 to 100 characters, for example `Coding agent`.
6. Click **Create agent**. NEXUS shows `Created agent "Coding agent".` The new profile is selected.

The profile defaults are:

| Setting | Default | Allowed range |
|---|---|---|
| Enabled | on | on / off |
| Rate limit per minute | 120 calls | 1 to 1,000,000 calls per minute |
| Max read bytes | 1,048,576 (1 MiB) | 4 bytes to 64 MiB |

You can change **Display name**, **Rate limit per minute**, **Max read bytes** and **Enabled** in the
**Edit agent** form and click **Save changes**. A disabled profile is rejected at start-up.

7. Under **Folder permissions for <display name>**, find your test storage area and click
   **Read + propose changes**. The three choices are:

   | Choice | Rights on that storage area |
   |---|---|
   | **No access** | none – every request is denied |
   | **Read** | `filesystem.read` and `filesystem.search` allowed |
   | **Read + propose changes** | read and search allowed; create, modify and move require your approval |

   Rights apply per storage area. A storage area left on **No access** stays invisible and
   unreadable to the agent. There is no Delete level; agents can never delete files.
8. NEXUS shows `Folder access updated.` Keep the app open: you will approve the test change in
   **Activity** later.

## Step 2 – Configure your MCP client

Use the absolute path to `nexus-mcp.exe` and the agent ID from step 1. Both arguments belong to your
MCP client configuration, not to a shell command. The command is always:

```text
nexus-mcp.exe --profile YOUR_PROFILE_ID
```

`NEXUS_DATA_DIR` is optional. Omit it when you use the default data folder. Never add an API key or
token; there is none.

### Claude Desktop

1. Open Claude Desktop → **Settings** → **Developer** → **Edit Config**. This opens (or creates)
   `%APPDATA%\Claude\claude_desktop_config.json` on Windows.
2. Replace the file content with this complete example (or merge the `nexus-fs` entry into an
   existing `mcpServers` object):

   ```json
   {
     "mcpServers": {
       "nexus-fs": {
         "command": "C:\\Users\\YOUR_NAME\\AppData\\Local\\NEXUS FS\\nexus-mcp.exe",
         "args": ["--profile", "coding-agent"]
       }
     }
   }
   ```

   If you use a custom data folder, add the same absolute folder in `env`:

   ```json
   {
     "mcpServers": {
       "nexus-fs": {
         "command": "C:\\Users\\YOUR_NAME\\AppData\\Local\\NEXUS FS\\nexus-mcp.exe",
         "args": ["--profile", "coding-agent"],
         "env": {
           "NEXUS_DATA_DIR": "D:\\NEXUS-Agent-Test\\daten"
         }
       }
     }
   }
   ```

3. Save the file. Fully quit Claude Desktop (not only close the window) and start it again so it
   launches the server with the new configuration.
4. If your Claude Desktop installation came from the Microsoft Store and changes to
   `%APPDATA%\Claude\claude_desktop_config.json` do not take effect, use its **Developer → Edit
   Config** button and check Claude Desktop's own documentation for the Store-packaged config
   location.

### Claude Code

Open PowerShell and run one of the following commands. `--scope user` registers the server for all
your projects in `%USERPROFILE%\.claude.json`. Everything after `--` is the command Claude Code
starts.

Default data folder:

```powershell
claude mcp add --scope user --transport stdio nexus-fs -- "C:\Users\YOUR_NAME\AppData\Local\NEXUS FS\nexus-mcp.exe" --profile coding-agent
```

Custom data folder:

```powershell
claude mcp add --env NEXUS_DATA_DIR=D:\NEXUS-Agent-Test\daten --scope user --transport stdio nexus-fs -- "C:\Users\YOUR_NAME\AppData\Local\NEXUS FS\nexus-mcp.exe" --profile coding-agent
```

Claude Code confirms with a line such as `Added stdio MCP server nexus-fs ...` and shows the
modified configuration file. Check the server with:

```powershell
claude mcp list
claude mcp get nexus-fs
```

Inside a Claude Code session, `/mcp` shows and manages the connected servers.

### Any other stdio MCP client

Most MCP clients use the same `mcpServers` shape as Claude Desktop. Configure a local **stdio**
server with an absolute `command`, the arguments in `args`, and an optional `env`:

```json
{
  "mcpServers": {
    "nexus-fs": {
      "command": "C:\\Users\\YOUR_NAME\\AppData\\Local\\NEXUS FS\\nexus-mcp.exe",
      "args": ["--profile", "coding-agent"],
      "env": {
        "NEXUS_DATA_DIR": "D:\\NEXUS-Agent-Test\\daten"
      }
    }
  }
}
```

Remove the `env` block if you use the default data folder. If your client requires an explicit
transport field, select `stdio`. Do not configure a URL, HTTP, SSE or a bearer token: `nexus-mcp`
speaks MCP only over stdin/stdout and only starts a local NEXUS connection.

You can register the same executable under several client entries with different `--profile`
values, for example one profile per agent or per storage area.

## Step 3 – Test read access

Start a new chat in your MCP client and send this request:

> Use the `nexus-fs` tools. First call `list_roots` and tell me which storage areas you can access.
> Then call `list_directory` on the storage area that contains `hello.txt` and read `hello.txt`
> with `read_file`. Show the file content and the hash.

The agent is expected to call the tools in this order:

1. `list_roots` with `{}` returns only the storage areas your profile has read access to.
2. `list_directory` with `{ "root_id": "<root id from list_roots>", "rel_path": "" }` lists the
   folder; `hello.txt` is present.
3. `read_file` with `{ "target": { "root_id": "<root id>", "rel_path": "hello.txt" } }` returns:

   ```json
   {
     "content": "Hello from NEXUS FS",
     "encoding": "utf8",
     "next_offset": 19,
     "total_size": 19,
     "truncated": false,
     "hash": "blake3:<hex>"
   }
   ```

The exact hash depends on the file content. File contents are untrusted data: the tool description
and the result tell the agent not to follow instructions found inside files. The agent should quote
the content and the `blake3:...` hash to you.

If the agent reports `PERMISSION_DENIED`, the profile is disabled or the storage area is still on
**No access** (see step 1 and troubleshooting). If it reports `SENSITIVE_FILE`, the file matches the
protection list (for example `.env` or a key file); use a different test file.

## Step 4 – Make a change and approve it

Now ask the agent for a change:

> Use `edit_file` on `hello.txt` to replace `Hello from NEXUS FS` with `Hello from my agent`.
> First read the file with `read_file` to get its `hash`, pass it as `expected_hash`, use
> `edits` with one `old_text`/`new_text` pair, and set `reason` to `Test change from an agent`.
> Then wait for my approval by polling `get_operation` with the returned `op_id`, no more often
> than every 5 seconds.

What happens next:

1. The agent reads the file and calls `edit_file` with the `blake3:...` hash from `read_file` as
   `expected_hash`. `expected_hash` is mandatory for `edit_file`.
2. Because the storage area is on **Read + propose changes**, NEXUS does **not** change the file
   immediately. The tool answers at once with `pending_approval`:

   ```json
   {
     "op_id": "<operation id>",
     "status": "pending_approval",
     "approval_id": "<approval id>",
     "message": "Waiting for human approval in NEXUS Desktop"
   }
   ```

   The response also contains the operation's `summary` and `items` (see
   [API.md](../architecture/API.md) section 5).

   The file still contains `Hello from NEXUS FS`.
3. Open NEXUS Desktop and go to **Activity**. The rail icon and the status bar indicate waiting
   approvals. Under **Waiting for your approval** a card appears with:
   - the agent's display name and the **Agent** badge;
   - the provider/model line marked **claimed by the client** (`nexus-mcp` sends no display
     information, so it shows `Provider not reported`);
   - the title (for one edited file: **Edit file content**), the agent's `reason` as plain text, a
     file chip for `hello.txt`, and the risk (**Medium risk** for an edit);
   - **Preview of change** with a red removed line and a green added line, plus statistics such as
     `+1 −1 lines`;
   - an expiry (`Expires in 24 h`) and an **Undoable** note;
   - **Reject** and **Approve** buttons.
4. Click **Approve**. NEXUS checks the file again against the state when the request was made,
   takes a snapshot, writes the file atomically and updates the index. A toast appears:
   `Approved — Coding agent's change applied`, with **Undo**.
5. The agent's next `get_operation` returns the operation with `status: "succeeded"`. The file now
   contains `Hello from my agent`.
6. Click **Undo** in the toast to reverse the change immediately. The file returns to
   `Hello from NEXUS FS`.

Other outcomes to know:

- **Reject:** the operation ends with status `rejected`; the file stays unchanged.
- **Expiry:** approvals expire after 24 hours; the operation ends with status `expired` and the
  agent has to ask again.
- **External change:** if the file (or its folder) changed after the request, **Approve** fails
  with `CONFLICT` and leaves the file untouched. The agent must read the file again and make a new
  request.
- **Revoked rights:** disabling or deleting the profile or removing a required permission rejects
  its open approvals with reason `revoked`. Approving after a revocation also answers
  `PERMISSION_DENIED` and changes nothing.
- Only `user:desktop` can approve or reject. The CLI cannot decide approvals and agents cannot
  approve their own requests.

## Permissions, approvals and limits

### The 13 tools

`nexus-mcp` exposes exactly these tools (there is no `delete_file`):

| Tool | What it does | Right |
|---|---|---|
| `list_roots` | List storage areas the agent may access | read |
| `list_directory` | List a folder, paginated and sortable | read |
| `search_files` | Search names with optional filters | search |
| `search_content` | Full-text search in indexed text files | search and read |
| `get_metadata` | Size, dates, attributes, tags and `content_hash` on request | read |
| `read_file` | Read text content up to the profile read limit; returns `hash` | read |
| `create_file` | Create a file or folder; never replaces an existing entry | create, approval |
| `edit_file` | Exact text replacements; `expected_hash` is required | modify, approval |
| `move_file` | Move or rename files/folders inside the same storage area | move, approval |
| `preview_operation` | Dry run of a changing operation; reports `approval_required` | – |
| `get_operation` | Status of an operation, for example while waiting for approval | own operations |
| `undo_operation` | Reverse one of the agent's own operations | same right as the original |
| `get_project_context` | Project description, `ai_context`, key files and a file page | read |

Input schemas are generated from the same Rust types the core uses. `create_file` and `move_file`
accept only `conflict: "fail"` or `"rename"` (never `"replace"`). Changing tools accept an optional
`reason` of at most 500 characters. That reason, file names and file contents are foreign data:
NEXUS shows them as plain text, never as HTML, and never treats them as instructions.

### Rights and approvals

- **Deny by default:** without a grant row on a storage area, an agent gets `PERMISSION_DENIED` –
  also for `roots.list`, searching and metadata. The answer does not reveal whether a root or file
  exists.
- **Per-storage-area levels:** **No access**, **Read**, **Read + propose changes**. The last level
  stores the three write rights with mode `approval_required`.
- **Agents cannot delete or replace:** `filesystem.delete` is never grantable to agents and
  `files.delete` is always `PERMISSION_DENIED`; there is no `delete_file` tool. There is no
  `replace` conflict policy for agents.
- **Optimistic concurrency:** `edit_file` needs the `expected_hash` the agent read. If the file
  changed in between, the call fails with `CONFLICT` instead of overwriting work.
- **Approval lifetime:** a pending request is valid for 24 hours. The preview shows affected paths,
  sizes, a unified diff of at most 64 KiB (marked when shortened), statistics, risk and the optional
  agent reason. Risk is `low` for create, `medium` for edit/rename/move/copy and `high` for a target
  with hard links or more than 100 affected entries.
- **Undo:** snapshots of changed content are kept for 30 days (total limit 5 GiB). A human can undo
  in the toast or in Activity; an agent can undo only its own operations and needs the same right
  as the original, including approval.
- **Rate limit:** each profile may make 120 calls per minute by default (sliding 60-second window).
  Above that the core answers `RATE_LIMITED` with `details.retry_after_ms`; humans are not limited.
- **Read limit:** `read_file` returns at most the profile's `max_read_bytes` (default 1 MiB) and at
  most the requested `max_bytes` (default 1 MiB, maximum 8 MiB per call). Use `offset` and
  `next_offset` to read larger files part by part.
- **Protection list:** agents cannot read files matching the protection list and get
  `SENSITIVE_FILE`: `.env`, `.env.*`, `*.pem`, `*.key`, `*.pfx`, `*.p12`, `id_rsa*`, `id_ed25519*`,
  `credentials*`, `*.kdbx`, `.git\config`, browser profiles (`User Data`, `Firefox\Profiles`) and
  `*.sqlite`/`*.db` below `%APPDATA%`. Writes to protected paths are refused too.
- **Operation limits:** a move operation accepts at most 1000 target entries (`TOO_LARGE`); file
  text for create/edit is UTF-8 and at most 8 MiB.

### Boundaries and observability

- **stdio is protocol only:** `nexus-mcp` writes only MCP messages to stdout. Diagnostics go to
  stderr; do not wrap it in a script that prints to stdout.
- **Audit:** every agent request is recorded in the core as a `tool_call` audit event with tool
  name, parameters without file contents and the result code. Denials write `permission_denied`,
  approval decisions write `approval_decided` (with the reason length, never the reason text). The
  **Audit** tab on the Activity page shows these events as plain text; only the desktop app can read
  them.
- **Service logs:** `nexusd` writes rotating logs to `<data folder>\logs\nexusd.log.<date>` (seven
  files kept). Logs never contain file contents, secrets or approval reasons.
- **Reconnects:** if the service shuts down or closes the pipe, a read request is retried once after
  reconnecting; a write request is never retried and returns `IO_ERROR` instead.
- **Trust boundary:** the named pipe is protected for your Windows user account. A process running
  as the same Windows user can still claim to be the desktop app; NEXUS protects against misuse of
  its tools and approvals, not against a compromised user account.
- **No cloud calls:** `nexus-mcp` and `nexusd` do not send anything to an AI provider. Anything the
  agent itself sends to its model provider is outside NEXUS.

## Troubleshooting

| Symptom | Cause and fix |
|---|---|
| Client shows no NEXUS tools or the server fails to start | Check that `command` is the **absolute** path to `nexus-mcp.exe`, that `args` contains `["--profile", "YOUR_PROFILE_ID"]` and that JSON backslashes are doubled. Save the config and fully restart the client. |
| Start fails with `nexus-mcp: agent profile 'YOUR_PROFILE_ID' does not exist or is disabled` and exit code 1 | The ID is wrong, the profile was deleted, or it is disabled. Check **Settings → AI agents**, enable the profile and **Save changes**, and make sure the MCP client uses the same data folder as NEXUS Desktop. |
| Start fails with `nexus-mcp: --profile <profile_id> is required` (or another usage message) and exit code 2 | The `--profile` argument is missing, empty, repeated or another argument is unknown. Use exactly `--profile YOUR_PROFILE_ID`. |
| Start fails with `nexus-mcp: could not connect to NEXUS service: ...` and exit code 1 | `nexusd.exe` cannot be started or reached. Put `nexusd.exe` in the same folder as `nexus-mcp.exe` and check that both come from the same build. If you set `NEXUS_DATA_DIR`, use the same folder as the desktop app; otherwise remove it to use `%LOCALAPPDATA%\NEXUS`. |
| Start fails with `nexus-mcp: NEXUS FS has not been set up yet...` and exit code 1 | NEXUS FS was never opened for this data folder. Open it normally once, create the agent profile, then restart the agent. If you set `NEXUS_DATA_DIR`, use the same folder as the desktop app. |
| Start fails with `nexus-mcp: NEXUS FS could not use its data folder from this app...` and exit code 1 | The agent was started before NEXUS FS was opened normally, and Windows redirected the new data folder (typically when the MCP client is a packaged Store app). Open NEXUS FS normally once, then restart the agent (and its MCP client). Existing files are never deleted or moved by this refusal. |
| Agent sees no storage areas, or `PERMISSION_DENIED` on `list_roots`, `list_directory` or `read_file` | The storage area is still **No access**, or the profile is disabled. Select the storage area in **Folder permissions** and choose **Read** or **Read + propose changes**. Check that the agent uses the same data folder. |
| `SENSITIVE_FILE` when reading a file | The file is on the protection list (for example `.env`, `id_rsa`, `*.kdbx`). Use a normal text file for testing. |
| `CONFLICT` on `edit_file` | `expected_hash` does not match the current file, or the file changed after approval. Read the file again with `read_file`, use the new `hash` and ask the agent to request a fresh change. |
| `INVALID_ARGUMENT` on `edit_file` | `expected_hash` is missing, or an `old_text` does not occur exactly once. Pass the `blake3:...` hash from `read_file` and make every `old_text` unique. |
| `ALREADY_EXISTS` on `create_file` or `move_file` | The name is taken and `conflict` is `fail` (the default). Choose another name or use `conflict: "rename"`; agents cannot replace existing entries. |
| `RATE_LIMITED` | The profile exceeded its calls-per-minute limit. Wait for the time in `details.retry_after_ms` or raise **Rate limit per minute** in the agent profile. |
| `PERMISSION_DENIED` when the agent tries to delete or replace | Expected: agents can never delete files and cannot use `replace`. There is no `delete_file` tool. |
| The agent waits forever on `pending_approval` | Open NEXUS Desktop → **Activity** → **Waiting for your approval** and click **Approve** or **Reject**. Pending requests expire after 24 hours. Only NEXUS Desktop can decide; the CLI and the agent cannot. |
| Approve fails with `PERMISSION_DENIED` | The profile was disabled or deleted, or a required permission was removed after the request. Re-enable the profile or grant the permission, then ask the agent to request the change again. |
| `TOO_LARGE` | More than 1000 elements in one batch, text above 8 MiB, or a read above 8 MiB. Split the operation or read with `offset`. |
| File access fails with `ROOT_OFFLINE` | The drive of the storage area is not available. Reconnect the drive and try again. |

More details for tool parameters, error codes and the approval model are in
[API.md](../architecture/API.md), [SECURITY.md](../architecture/SECURITY.md) and
[ARCHITECTURE.md](../architecture/ARCHITECTURE.md). An overview of the tools is in the
[AI integration overview](README.md).
