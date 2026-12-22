# Installing, updating and uninstalling NEXUS FS

This guide covers the Windows installer for NEXUS FS 0.1.0 (D-149, D-150). It is written for
people who use the installed programs without any development tools. For a short walkthrough see
the [quickstart](quickstart.md).

## Installer package

The release package consists of two files:

- `NEXUS-FS_0.1.0_x64-setup.exe` – the per-user NSIS installer
- `NEXUS-FS_0.1.0_x64-setup.exe.sha256` – the SHA-256 checksum of the installer

The installer is **not code-signed** in 0.1.0 (D-150). Windows SmartScreen may show a warning such
as "Windows protected your PC". Confirm the checksum first, then choose **More info → Run anyway**
if you trust the package. Code signing can be added in a later version.

Check the checksum in PowerShell before you start:

```powershell
(Get-FileHash '.\NEXUS-FS_0.1.0_x64-setup.exe' -Algorithm SHA256).Hash
Get-Content '.\NEXUS-FS_0.1.0_x64-setup.exe.sha256'
```

The hash printed by `Get-FileHash` must match the first value in the `.sha256` file. The file
contains `<hash> *<file name>` on one line.

## Requirements

- Windows 11 (x64) with NTFS or ReFS
- WebView2 Runtime – included with Windows 11; see [WebView2 on a PC without the runtime](#webview2-on-a-pc-without-the-runtime)
- No administrator rights: the installer always installs for the current Windows user

## Install

1. Verify the checksum as described above.
2. Run `NEXUS-FS_0.1.0_x64-setup.exe` and follow the wizard. No elevation prompt appears because the
   installation is per user.
3. Start **NEXUS FS** from the Start menu or the desktop shortcut.

The installer places the programs in `%LOCALAPPDATA%\NEXUS FS`:

| File | Purpose |
|---|---|
| `nexus-desktop.exe` | Desktop application |
| `nexusd.exe` | Background service; the desktop app, CLI and MCP server start it from this folder |
| `nexus.exe` | Command-line client |
| `nexus-mcp.exe` | MCP server for AI agents |
| `uninstall.exe` | Uninstaller |
| `LICENSE.txt` | License of NEXUS FS: free to use, no redistribution |
| `THIRD-PARTY-NOTICES.txt` | License texts of the bundled third-party packages |

The installer also creates Start menu and desktop shortcuts and an entry for the current user in
**Installed apps** (`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\NEXUS FS`).

## WebView2 on a PC without the runtime

Windows 11 ships with the WebView2 Evergreen Runtime. The installer uses the Tauri
`downloadBootstrapper` mode with silent installation:

- If the runtime is present (read from the Windows registry), the installer skips this step and
  needs no internet connection.
- If the runtime is missing, the installer downloads the small Microsoft bootstrapper
  (`https://go.microsoft.com/fwlink/p/?LinkId=2124703`) and installs the Evergreen Runtime
  silently. This requires an internet connection.
- If the download or the runtime installation fails, the installer stops with an error and does not
  copy the NEXUS FS files. The full WebView2 runtime (about 127 MB) is not bundled, so the
  installer stays small.

The desktop application needs WebView2 to display its window. On Windows 11 the runtime is already
installed; see `DEVELOPMENT.md` for the manual fallback on older systems.

## Data folders

NEXUS FS keeps its data outside the installation directory. The installer, an update and the
uninstaller never delete or modify these folders:

| Data | Default location |
|---|---|
| Application data (database, backups, snapshots, logs) | `%LOCALAPPDATA%\NEXUS` |
| Managed folder (optional, ordinary user files) | `%USERPROFILE%\NEXUS` |
| Storage areas added by the user | The folders the user chose |

`NEXUS_DATA_DIR` redirects the application data folder to another absolute folder. Set the same
value for the desktop app, `nexus.exe` and `nexus-mcp.exe` if you use a custom data folder.

The WebView2 profile below `%LOCALAPPDATA%\com.nexusfs.desktop` is also left in place by an
uninstaller run.

## Command line and MCP with the installed programs

Use the executables in `%LOCALAPPDATA%\NEXUS FS`. `nexus.exe` and `nexus-mcp.exe` start
`nexusd.exe` from the same folder when no service is running for the chosen data folder.

```powershell
& "$env:LOCALAPPDATA\NEXUS FS\nexus.exe" status
& "$env:LOCALAPPDATA\NEXUS FS\nexus.exe" roots list
```

An MCP client entry for the installed MCP server looks like this (replace `YOUR_PROFILE_ID` with an
agent ID created in **Settings → AI agents**):

```json
{
  "mcpServers": {
    "nexus-fs": {
      "command": "C:\\Users\\YOUR_NAME\\AppData\\Local\\NEXUS FS\\nexus-mcp.exe",
      "args": ["--profile", "YOUR_PROFILE_ID"]
    }
  }
}
```

See [Connect an agent](ai/connect-an-agent.md) for the full MCP setup.

## Update

Run the installer of the newer version over the existing installation. You do not need to
uninstall first and you do not need to close NEXUS FS manually.

Before files are copied, the installer closes a running desktop window so it can store its window
state, stops a running `nexusd.exe` service and then lets the installer check again that
`nexus-desktop.exe` is no longer running. If the running programs cannot be stopped, the wizard
stops before changing any program file, so an update never leaves a half-written installation
behind. The program files in `%LOCALAPPDATA%\NEXUS FS` are replaced, the shortcuts and the
**Installed apps** entry are kept, and all data folders from [Data folders](#data-folders) stay
untouched.

## Uninstall

Open **Settings → Apps → Installed apps**, choose **NEXUS FS** and select **Uninstall**, or run
`%LOCALAPPDATA%\NEXUS FS\uninstall.exe` directly.

If NEXUS FS or `nexusd.exe` is running, the uninstaller stops both first in the same way as an
update. It removes only:

- the program files in `%LOCALAPPDATA%\NEXUS FS` (including `uninstall.exe`)
- the Start menu and desktop shortcuts
- the **Installed apps** entry for the current user

It does **not** delete `%USERPROFILE%\NEXUS`, `%LOCALAPPDATA%\NEXUS`, the WebView2 profile below
`%LOCALAPPDATA%\com.nexusfs.desktop`, or any storage area and its files. Remove the managed folder
yourself in Explorer only when you are sure that you no longer need its files (D-105).

### Credential Manager entries

API keys for AI providers are stored in the Windows Credential Manager of the current user, under
target names `NEXUS/ai-provider/<provider_id>` (D-147, SECURITY.md 7). They are not part of the
installation and the uninstaller does not remove them, so a later reinstall keeps the keys you
configured.

To remove keys:

- before uninstalling, open **Settings → AI providers** in NEXUS FS and remove each provider; or
- open **Credential Manager → Windows Credentials → Generic Credentials** and delete the entries
  whose names start with `NEXUS/ai-provider/`; or
- run `cmdkey /delete:NEXUS/ai-provider/<provider_id>` for each provider.

Never put a key into a script, a log or a bug report.

## Building the installer from source

`scripts/build-installer.ps1` builds all release programs, the NSIS installer and its `.sha256`
file outside the repository. See `DEVELOPMENT.md` for the prerequisites and the exact command.
A local build is named `NEXUS FS_<version>_x64-setup.exe`; the published file uses a hyphen instead of the space.
