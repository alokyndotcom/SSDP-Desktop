<p align="center">
  <img src="assets/og.png" alt="SSDP - Simple Secure Dump Place" width="720" />
</p>

# SSDP Desktop App

Tray app for Linux and Windows that turns a screen region into an SSDP link. It is images-only: short links and text pastes live on `ssdp.cc`. See [SSDP.md](SSDP.md) for the website, Worker API, and Cloudflare deployment.

Built with **Rust + Tauri 2** and a small static HTML/CSS/JS UI in `ui/`.

## Features

- Runs in the system tray (`Login…`/`Logout`, `Settings…`, `Exit`).
- Single instance: launching SSDP again focuses the existing tray app instead of starting a second copy.
- Global screenshot shortcut, default `PrintScreen`. In Settings click **Record**, press the key combination, then **Save**. `Esc` cancels recording. On Windows a dedicated low-level keyboard hook takes `PrintScreen` before Snipping Tool (with a 15-second watchdog that re-asserts the registry setting and reinstalls the hook if Windows drops it), disables both Windows Print-Screen-to-Snipping registry values and broadcasts the keyboard setting change, and keeps a global-hotkey backup; on Linux X11 the app frees a conflicting Cinnamon/GNOME `PrintScreen` binding (and restores it if registration still fails) so the SSDP overlay opens instead of the system tool. If another app also intercepts `PrintScreen`, SSDP may only override it when SSDP is started as administrator. On Windows, when SSDP is not elevated, Settings shows an **Administrator** card with a **Restart as administrator** button; the app relaunches through the UAC prompt and opens Settings again.
- Press the shortcut, drag a region across one or more monitors, and the crop is copied to the clipboard as an image.
- **Cloud sending:** toggle in Settings (on by default) with its own optional shortcut recorder (Record, Clear, Save) to switch cloud sending on/off from anywhere. When on and connected, captures are compressed to WebP (adaptive quality, target 600 KB or less), uploaded to `ssdp.cc`, and the link replaces the clipboard image. When off, captures stay local.
- **Offline saving:** disconnected captures (or Cloud sending off) stay on the clipboard and are saved as lossless PNG files in the Offline saving folder (default `~/Pictures/SSDP`). Click the folder path in Settings to open the native folder picker; the folder is created automatically on startup if missing.
- **Windows capture:** uses Windows Graphics Capture (`xcap` `wgc` feature) and forces opaque alpha, avoiding GDI capture artifacts/green lines and transparent clipboard images.
- Browser device login with short-lived access tokens (1 hour) and rotating refresh tokens (90 days). No static API token is stored.
- Connection heartbeat every 30 minutes, updated after every capture.
- System notification when the app starts, showing the current capture shortcut.
- Optional **Startup** switch in Settings to launch SSDP automatically when you sign in (Linux and Windows).
- Signed automatic updates (Settings → Updates, or tray → **Check for Updates…**); the app restarts automatically after installing an update.
- Linux AppImage self-integrates on first launch: adds **SSDP** to the applications menu/search bar, enables startup at sign-in, and refreshes the launcher after every update/launch. On Windows the NSIS installer adds menu entries and the first launch enables startup.
- Compact Settings window with internal scrolling and smooth wheel scrolling so it fits smaller screens.
- Config is stored in `~/.config/com.alokyn.shot/config.json` on Linux and `%APPDATA%\com.alokyn.shot\config.json` on Windows, with `0600` permissions on Unix.

## Project layout

```
.
├── ui/                         Static settings window and overlay
│   ├── index.html
│   ├── main.js
│   ├── auth.js
│   ├── shortcut-recorder.js
│   ├── updater.js
│   ├── style.css
│   ├── overlay.html
│   └── overlay.js
├── src-tauri/
│   ├── Cargo.toml
│   ├── tauri.conf.json         Bundles, updater pubkey, endpoints
│   ├── capabilities/
│   ├── icons/
│   ├── build.rs
│   └── src/
│       ├── main.rs
│       ├── lib.rs              App setup and command registration
│       ├── capture.rs          Screen capture, overlay, WebP encoding
│       ├── clipboard.rs        Clipboard worker thread
│       ├── commands.rs         Settings, tokens, URL opener
│       ├── config.rs           Config, offline paths, validation
│       ├── state.rs            Shared app state
│       ├── tray.rs             Tray menu and actions
│       └── updater.rs          Signed update check/install/restart
├── scripts/
│   ├── setup-linux.sh          Installs Linux build libraries + rustup
│   ├── bump-app-version.mjs    Updates version in Tauri/Cargo/UI files
│   └── configure-updater.mjs   Sets GitHub release updater endpoint in CI
└── .github/workflows/release.yml
```

## Run locally

### Linux (Mint / Ubuntu / Debian)

```bash
chmod +x scripts/setup-linux.sh
./scripts/setup-linux.sh
cd src-tauri
cargo run
```

The app starts in the tray. Click the tray icon → **Settings…**.

### Windows

1. Install Rust (MSVC toolchain): <https://rustup.rs>
2. Install Visual Studio Build Tools with **Desktop development with C++**.
3. WebView2 is preinstalled on Windows 10/11.
4. From the project folder:

```powershell
cd src-tauri
cargo run
```

If `PrintScreen` is taken by Snipping Tool or another capture app, turn off **Settings → Accessibility → Keyboard → Use the Print Screen key to open Snipping Tool** and/or use the **Restart as administrator** button in SSDP Settings, or record a different shortcut in SSDP Settings.

## Build installers

Install the Tauri CLI once (the GitHub Actions workflow installs it automatically):

```bash
npm install -g @tauri-apps/cli@^2
```

Linux AppImage:

```bash
TAURI_SIGNING_PRIVATE_KEY="$HOME/.tauri/ssdp.key" \
TAURI_SIGNING_PRIVATE_KEY_PASSWORD="" \
tauri build --bundles appimage
```

On first launch the AppImage creates `~/.local/share/applications/ssdp.desktop` and an icon, so **SSDP** appears in the applications menu/search bar, and enables the Startup entry (it can be turned off in Settings → Startup later). Launching/updating refreshes the desktop entry to the current AppImage path.

Windows NSIS installer (run on Windows):

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = "$env:USERPROFILE\.tauri\ssdp.key"
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
tauri build --bundles nsis
```

Bundles are written under `src-tauri/target/release/bundle/`:
- Linux: `appimage/*.AppImage` + `.sig` (auto-updating)
- Windows: `nsis/*-setup.exe` + `.sig` (auto-updating)

Only AppImage (Linux) and NSIS (Windows) are auto-updated. Raw binaries must be replaced manually with the new version.

## Auto updater and GitHub Releases

The app uses Tauri's official updater plugin. Updates must be signed:

- Public key: stored in `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`).
- Private key: generated at `~/.tauri/ssdp.key` (outside this repo). **Back it up and never commit it.** Losing it means existing installs can no longer receive updates; leaking it lets someone sign malicious updates.

Generate a new keypair only if rotating keys:

```bash
npx @tauri-apps/cli signer generate -w ~/.tauri/ssdp.key
```

Add these GitHub repository secrets (Settings → Secrets and variables → Actions):

| Secret | Value |
| --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY` | Content of `~/.tauri/ssdp.key` (the private key file) |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Password chosen when generating the key (empty string if none) |

If the key was generated without a password, leave `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` empty.

### Release workflow

`.github/workflows/release.yml` runs on `v*` tags (or manually from Actions):

1. Builds Linux AppImage (Ubuntu 24.04) and Windows NSIS installer.
2. Signs updater bundles with the private key secret.
3. Creates a GitHub Release named `SSDP vX.Y.Z`.
4. Uploads installers, `.sig` files, and `latest.json`.
5. Generates and uploads `SHA256SUMS.txt` for all release assets.

Windows installer metadata uses publisher `SSDP`, homepage `https://ssdp.cc`, and copyright `© 2026 SSDP` (no Authenticode certificate yet, so Windows may still show an unknown-publisher prompt). Verify a download with:

```bash
sha256sum -c SHA256SUMS.txt
```

Push the repo to GitHub once, then release:

```bash
node scripts/bump-app-version.mjs 0.3.1
git add -A
git commit -m "Release v0.3.1"
git tag v0.3.1
git push origin main --follow-tags
```

Or use **Actions → Release desktop app → Run workflow**; the tag is created from the version in `src-tauri/tauri.conf.json`.

The updater endpoint is:

```
https://github.com/alokyndotcom/SSDP-Desktop/releases/latest/download/latest.json
```

`scripts/configure-updater.mjs` verifies/replaces the endpoint in CI from `GITHUB_REPOSITORY` and checks that the pushed tag matches the app version.

### How updates work in the app

- The app checks for an update in the background after launch and when you click **Check** in Settings → Updates.
- If a newer signed version is available, click **Download & install**; Tauri verifies the signature before installing.
- After installation the app restarts automatically so the new version is applied (Windows installer handles the restart; Linux/macOS restart from the app). **Restart to update** remains as a manual fallback if needed.
- Endpoint config, pubkey, and artifact generation are in `src-tauri/tauri.conf.json` (`bundle.createUpdaterArtifacts` and `plugins.updater`).

## Settings

- **Image Hosting:** shortcut recorder + link expiry (`No expiry`, `1 hour`, `1 day`, `1 week`, `1 month`).
- **Cloud sending:** switch to upload captures to SSDP or keep them local (clipboard + PNG offline), plus an optional global shortcut to toggle it (Record, Clear, Save).
- **Offline saving:** folder for PNG copies when offline (click the path to open the OS folder picker; missing folder is created at startup).
- **Startup:** toggle to launch SSDP in the tray when you sign in to your computer.
- **SSDP account:** Connect with SSDP / Disconnect and connection status.
- **Updates:** current version, Check, Download & install (restarts automatically after install). The tray menu also has **Check for Updates…**.
- Closing the window hides it to the tray; **Exit** quits.

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| No tray icon | Install runtime package `libayatana-appindicator3-1` and make sure your panel has a tray applet. |
| `Could not register ...` shortcut | The shortcut is taken by the desktop; record a different one in Settings. |
| PrintScreen opens another app | In SSDP Settings click **Restart as administrator** so it can override another app intercepting `PrintScreen`. |
| Shortcut recording does nothing | Keep the Settings window focused while pressing the keys; `Esc` cancels. |
| Nothing on clipboard after capture | Use an X11 session; some Wayland compositors block global shortcuts/capture. |
| Update check says failed | The build still has the placeholder endpoint or cannot reach GitHub; use a release built by the workflow. |
| Linux build fails | Run `scripts/setup-linux.sh`. |
