# Quickstart – NEXUS FS 0.1.1

This short guide installs NEXUS FS on Windows 11, opens a first storage area, connects an AI agent
and removes the program again. It needs no development tools. The detailed reference is in
[Installing, updating and uninstalling](install.md) and
[Connect an agent](ai/connect-an-agent.md).

## 1. Check the download

The release package contains two files:

- `NEXUS-FS_0.1.1_x64-setup.exe`
- `NEXUS-FS_0.1.1_x64-setup.exe.sha256`

Open PowerShell in the folder that contains both files and compare the checksums:

```powershell
(Get-FileHash '.\NEXUS-FS_0.1.1_x64-setup.exe' -Algorithm SHA256).Hash
Get-Content '.\NEXUS-FS_0.1.1_x64-setup.exe.sha256'
```

The hash from `Get-FileHash` must match the first value in the `.sha256` file (the file contains
`<hash> *<file name>` on one line). Do not run the installer when the values differ.

## 2. Install and start

The installer is **not code-signed** in 0.1.1 (D-150). Windows SmartScreen may show a warning such
as "Windows protected your PC" or "Microsoft Defender SmartScreen prevented an unrecognized app
from starting". Confirm the checksum first, then choose **More info → Run anyway** if you trust the
package.

1. Double-click `NEXUS-FS_0.1.1_x64-setup.exe` and follow the wizard. It shows the license first. No administrator prompt
   appears: the installer always installs for the current Windows user in
   `%LOCALAPPDATA%\NEXUS FS`.
2. Start **NEXUS FS** from the Start menu or the desktop shortcut.
3. If WebView2 is missing, the installer downloads and installs the Microsoft Evergreen Runtime
   silently; this needs an internet connection. Windows 11 normally ships with it.

## 3. Open a first storage area

1. In NEXUS FS, click the **+** button with the tooltip **Add storage area** in the Workspace
   sidebar.
2. Tick the Windows folders you want to see, for example Desktop, Documents and Downloads, or a
   whole drive such as `D:`. For any other folder use **Choose another folder…**. Your files stay
   ordinary Windows files where they are; NEXUS only adds an index, history and safety nets on top.
   Files that exist only in OneDrive are listed, but not downloaded for the content search.
3. Wait until the status bar shows **Indexed**. Click a file to preview it, or press `Ctrl+K` to
   search names and contents.

To take a storage area out of NEXUS again, right-click it in the sidebar or use the **×** next to it.
Your files are not deleted. NEXUS forgets the tags, colors, favorites and agent access of the area.

You can also create the optional managed folder under `%USERPROFILE%\NEXUS` from the empty state or
the sidebar. Uninstalling NEXUS never deletes it or any other storage area.

## 4. Connect an agent (optional)

Agents need a profile and per-folder permissions. There is no password or token.

> The permissions apply to the NEXUS tools. An agent that can also run shell commands under your Windows account can reach
> your files without NEXUS. See [What the permissions protect against](ai/connect-an-agent.md#what-the-permissions-protect-against).

1. Open **Settings → AI agents**, click **New agent**, enter an agent ID (for example
   `coding-agent`) and a display name, and click **Create agent**.
2. Under **Folder permissions for <display name>** choose **Read** or **Read + propose changes**
   for your storage area. Agents can never delete files.
3. Open NEXUS FS normally **once before** starting the agent, so the shared data folder exists.
4. Configure your MCP client to start `nexus-mcp.exe` from `%LOCALAPPDATA%\NEXUS FS` with
   `--profile coding-agent`. A Claude Desktop entry looks like this (replace `YOUR_NAME`):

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

5. Restart the MCP client and ask the agent to call `list_roots` and `read_file`. When the agent
   proposes a change, it waits in **Activity** until you click **Approve** or **Reject**.

The complete setup for common stdio MCP clients, including custom data folders and
troubleshooting, is in [Connect an agent](ai/connect-an-agent.md).

## 5. AI providers (optional)

Open **Settings → AI providers** to add an OpenAI-compatible provider.

- **Local** providers on a loopback address (for example Ollama at `http://127.0.0.1:11434/v1`)
  run on this PC and need no API key.
- **Cloud providers are experimental in 0.1.1** (D-152). Sending to a real cloud provider has not
  been fully verified yet. The app labels a cloud provider as **Experimental** in the provider form
  and in the AI Workspace. All three safeguards still apply: allow file contents on the provider,
  allow cloud AI for the storage area and confirm every file send in the dialog.

API keys are stored only in the Windows Credential Manager under `NEXUS/ai-provider/<provider_id>`.

## 6. Uninstall

1. Open **Settings → Apps → Installed apps**, choose **NEXUS FS** and select **Uninstall**, or
   run `%LOCALAPPDATA%\NEXUS FS\uninstall.exe`.
2. If NEXUS FS or its background service is running, the uninstaller stops both first.
3. The uninstaller removes only the program files, the Start menu and desktop shortcuts and the
   **Installed apps** entry. It keeps `%USERPROFILE%\NEXUS`, `%LOCALAPPDATA%\NEXUS`, the WebView2
   profile and all storage areas and their files.
4. Remove API keys separately in **Settings → AI providers** before uninstalling, or delete the
   entries starting with `NEXUS/ai-provider/` in **Credential Manager → Windows Credentials**.

See [Data folders](install.md#data-folders) and [Credential Manager entries](install.md#credential-manager-entries)
for the exact locations.
