# <img align="center" src="https://github.com/drlight17/ribbons-tauri/raw/main/ribbons%20publish.jpg">
Famous Windows-like Ribbons Screensaver rewritten for multi-platform support with **Tauri 2 (Rust)**.

<table>
  <thead>
    <tr>
      <th>Style</th>
      <th>Example</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>New modern</strong></td>
      <td><img src="https://github.com/drlight17/ribbons-tauri/raw/main/ribbons_modern-example.gif" width="100%"></td>
    </tr>
    <tr>
      <td><strong>Classic polygon</strong></td>
      <td><img src="https://github.com/drlight17/ribbons-tauri/raw/main/ribbons-example.gif" width="100%"></td>
    </tr>
  </tbody>
</table>

## Minimum OS requirements

- macOS 14.6+
- Windows 10+
- Linux with a modern kernel (>= 6.x) and PipeWire/PulseAudio

## Download and install

Go to the landing page https://ribbons.drlight.fun, download the latest build for your platform and follow the installer.

## Settings

Settings are stored in `config.json` in the same per-user locations as before:

- Windows: `%AppData%\Ribbons Screensaver`
- Linux: `~/.config/Ribbons Screensaver`
- macOS: `~/Library/Application Support/Ribbons Screensaver`

Development builds use a `-dev` suffix.

Appearance profiles save the visual setup only (engine, background, colors, ribbons, date/time) under a name and can be switched from the settings window. Changing any appearance option after loading a profile switches the selection back to the current settings. Profiles can be exported individually, in groups, or all at once, and imported from a JSON file to move them between machines.

## Linux notes

- Fullscreen detection uses **wctx** on Wayland and **xprop** on X11. On Wayland, install `wctx` and enable its user daemon. On X11, install `xprop`.
- Idle/user activity is read from `/dev/input/event*` (evdev), which is reliable on KWin/Wayland where `ScreenSaver.GetActiveTime` often returns 0. Input devices are rescanned every second, so devices created by remote-desktop software (Sunshine, RustDesk, xrdp, VNC, MeshCentral, etc.) start counting without an app restart; on X11 remote sessions the X11 idle time is also considered. Add the user to the `input` group and log in again:
  `sudo usermod -aG input $USER`.
- Screen lock/suspend events use freedesktop DBus services (`org.freedesktop.ScreenSaver`, `org.freedesktop.login1`). If evdev is unavailable the app falls back to DBus idle time and simply skips activity-based auto-stop until input becomes readable.
- System audio detection uses `parec` against the default monitor source (`@DEFAULT_MONITOR@`).
- On Wayland, support depends on the compositor. KDE Plasma and GNOME are the tested environments.

### <ins>So for all the platforms make sure to disable "native" screensaver to prevent conflicts!</ins>

After app startup check it's settings in tray menu:
<img align="center" width="200" src="https://raw.githubusercontent.com/drlight17/ribbons-electron/refs/heads/main/3.png">

## Building from source

Install the platform build dependencies. On Arch/CachyOS, Debian/Ubuntu the helper script covers the common packages:

```bash
chmod +x ./prepare.sh
./prepare.sh
```

Then:

```bash
npm run dev        # development
npm run build      # platform bundles
npm run help       # all build commands and paths
```

On Linux the build helpers run Tauri through `fakeroot` when available. This
makes `.deb` archives use root-owned entries; without it, users with UID/GID
values longer than six digits can produce a corrupt package header.

Build helpers from the original project are still available:

```bash
npm run build-json
npm run build-deb
npm run build-rpm
npm run build-AppImage
npm run build-targz
npm run build-exe
npm run build-msi
npm run build-zip
npm run build-dmg
npm run build-zip-mac
npm run build-linux   # rpm + deb + tar.gz + AppImage
npm run build-win     # zip + msi + nsis
npm run build-mac     # dmg + zip for x86_64 and arm64
npm run build-mac -- --universal   # one universal dmg + zip
```

`build-mac` runs on either Intel or Apple Silicon macOS, installs the required Rust targets, and produces signed x86_64 and arm64 artifacts in `src-tauri/target/<target>/release/{bundle,}`. `latest.json` and `latest-mac.json` then contain both `darwin-x86_64` and `darwin-aarch64`. Use `--universal` for a single universal build instead.

`npm run block` creates `UPDATE_BLOCK` before a build; `npm run unblock` removes it. The deb and rpm helpers block self-updates because Tauri’s updater only supports AppImage on Linux; deb/rpm installations should update through the OS package manager. As an extra safeguard, packaged Linux builds only enable self-update when running as an AppImage (`APPIMAGE` is set). The dmg helper does not block self-updates.

### Updater signing

Tauri verifies update artifacts. The repository ships a placeholder key so development builds work without signing. For production self-updates:

1. Generate a key pair with `npx @tauri-apps/cli signer generate`.
2. Replace `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`.
3. Set `TAURI_SIGNING_PRIVATE_KEY` (or `TAURI_SIGNING_PRIVATE_KEY_PATH`) (and its password `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`) when building.
4. Build on each OS. Each build writes a per-platform manifest that contains both its updater `platforms` entries and the full list of signed bundles:
   - `latest-linux.json` — AppImage, deb and rpm
   - `latest-win.json` — MSI and NSIS installer
   - `latest-mac.json` — app updater archive and signed DMG
5. Copy those three files into one checkout (the repository root) and merge them into a single updater manifest:
   ```bash
   npm run merge-latest
   # or: node scripts/merge-latest.mjs latest-linux.json latest-win.json latest-mac.json -o latest.json
   ```
6. Upload the merged `latest.json` together with every signed artifact it references. The per-platform `latest-*.json` files are optional release assets; the updater only reads `latest.json`.

The merged `latest.json` keeps the updater `platforms` map (one preferred artifact per OS/arch, e.g. AppImage on Linux) and also contains a `bundles` array with every signed bundle, including deb and rpm. Tauri’s updater ignores `bundles`; use it for release tooling or manual downloads.

### GitHub Actions release

`.github/workflows/release.yml` builds all platforms on pushes to version branches (for example `1.0.7`) or manual dispatch, using the package version as the release tag (on version branches this equals the branch name; on `main` it uses the current version from `package.json`). The CI build pins Node 24.11.0, npm 11.6.1 and `@tauri-apps/cli` 2.13.1 to match the local build environment, and builds Linux on Ubuntu 24.04 so the AppImage bundles a recent WebKitGTK/GTK (Ubuntu 22.04's older WebKitGTK made canvas blur rendering very slow). It builds Linux (AppImage, deb, rpm, tar.gz), Windows (zip, msi, NSIS exe) and macOS x86_64 + arm64 (app.tar.gz, dmg, zip), requires a `.sig` for every updater artifact, merges `latest-linux.json`, `latest-win.json` and `latest-mac.json` into one `latest.json`, and creates (or replaces) a draft GitHub Release for the tag with all artifacts and the merged manifest.

Required repository secrets:

- `TAURI_SIGNING_PRIVATE_KEY` — contents of the Tauri minisign private key
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — password for that key

Optional native code signing secrets:

- macOS: `APPLE_CERTIFICATE` (base64 `.p12`), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`
- Windows: `WINDOWS_CERTIFICATE` (base64 `.pfx`), `WINDOWS_CERTIFICATE_PASSWORD`, `WINDOWS_TIMESTAMP_URL` (defaults to `http://timestamp.digicert.com`)

Until then, the version-check dialog still works and the **Yes** button opens the release page.

## Architecture

```
ui/                 # HTML/CSS/JS renderer (ribbon engines, settings, update dialog)
src-tauri/src/      # Rust backend
  config.rs         # JSON store + defaults (same config.json keys)
  windows.rs        # screensaver/settings windows, fullscreen, options IPC
  tray.rs           # tray icon and dynamic menu
  monitor.rs        # idle/fullscreen/activity loop
  media.rs          # system audio RMS detection
  active_window.rs  # cross-platform active-window/fullscreen detection
  system_events.rs  # lock/suspend listeners and resume watchdog
  autostart.rs      # startup integrations and app restart
  updates.rs        # GitHub version checks and updater dialog
legacy-electron/    # original Electron main process, kept for reference
```

The renderer talks to Rust through `ui/tauri-ipc.js`:

- `send(event, payload)` → `renderer_message` command.
- `on(event, handler)` → Tauri event listener.
- Backend → window events: `send-options`, `send-stop`, `send-pause`, `show-close-btn`, `ribbons-settings-load`.

## Special thanks to

- [madve2](https://github.com/madve2) for the [electron-screensaver-seed repo](https://github.com/madve2/electron-screensaver-seed) that was partly used to create the initial Electron app.
- [fadyehabamer](https://github.com/fadyehabamer) for the [Ribbons-Screensaver repo](https://github.com/fadyehabamer/Ribbons-Screensaver) that is the basis for the graphics.
- [CilginSinek](https://github.com/CilginSinek) for [electron-native-screenshare](https://github.com/CilginSinek/electron-native-screenshare), which inspired the system-audio detection approach.

All rights belong to their authors.
