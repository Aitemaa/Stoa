# Stoa Hub: Product Requirements Document

| | |
|---|---|
| **Product** | Stoa Hub (`stoa`), instant native hub to install, update, open and remove the suite's apps |
| **Family** | **K · A · R · E · L · I** suite: **K**lio Pad (notes), **A**rgus Snap (screenshot & OCR), **R**hea Reel (replay & clip recorder), **E**nki Darkroom (photo editor), **L**yra Audio (soundboard & voice), **I**ris Loupe (image viewer), **G**olem Macro (keyboard & mouse macros), **Stoa Hub** (suite hub) |
| **Owner** | Ignatius Karel |
| **Status** | Draft v0.1 |
| **Date** | 2026-12-31 |
| **Language** | 100% Rust |

---

## 1. Summary

**Stoa Hub** (`stoa`) is one small window for the whole suite on **Windows 10/11** and **Linux (Wayland)**. It shows which apps are installed, installs the ones that aren't, updates them, opens them and removes them. It replaces visiting seven GitHub release pages and picking the right file on each.

A **stoa** was the covered colonnade beside an ancient Greek market square: many columns under one roof. Each app is a column and Stoa is the roof. It takes the final **S** in **K · A · R · E · L · I · G · N · A · T · I · U · S**, leaving N, A, T, I and U for future apps.

## 2. Problem & Baseline

Today, a user who wants the suite has to:

1. Find seven repositories.
2. Choose between a setup file, a zip and a bare `.exe` on Windows, or unpack a tarball and run a script on Linux.
3. On Windows, probably pass a SmartScreen warning for each app, because nothing is code-signed.
4. Check seven pages again later, because no app tells them about updates.

JetBrains Toolbox, Steam and the Epic Games Launcher solve this for their own catalogs. They also bring accounts, background processes or a web-based interface that would dwarf apps this small.

> No competitor numbers are quoted here because none have been measured. Measuring JetBrains Toolbox (install size, RAM, cold start) on the reference PC is an M0 deliverable.

## 3. Goals and Non-Goals

### Goals

1. **One download for the suite.** From a fresh Stoa install, any app is one click away.
2. **Updates people notice.** Opening Stoa shows what is out of date, and one button updates everything.
3. **Never run an unverified file.** Every download is checked against a signed catalog first.
4. **Respect what is already there.** Find apps installed by hand, never touch user data, and never close a running app without asking.
5. **Same feel as the suite.** Shared palette, Archivo, one red accent, instant start, and nothing left running after close.

### Non-Goals (v1)

- Searching or launching other programs. That would be a separate app.
- Third-party apps or user-added sources.
- Accounts, telemetry, ads or cloud sync.
- A background service, tray icon or automatic silent updates.
- Changing settings inside the other apps.
- Choosing older versions or beta channels.
- Moving user data between apps.
- Native ARM64, macOS or X11-only builds.

## 4. Performance & Footprint Budgets

| Metric | Target | CI hard cap |
| :--- | :--- | :--- |
| **`stoa` release binary** | ≤ 3 MiB | ≤ 5 MiB |
| **`stoactl` release binary** | ≤ 2 MiB | ≤ 3 MiB |
| **Private RAM, home view** | ≤ 15 MB | — |
| **Cold start to first usable frame** | ≤ 50 ms | — |
| **UI latency, including during downloads** | ≤ 16 ms | — |
| **Idle CPU / processes after close** | 0.0% / 0 | 0% |

The first frame uses the cached catalog and local state. The network is never on the startup path.

## 5. Functional Requirements

### 5.1 Home

- A list with one row per released app: icon, name, what it does, installed version, status and one main button. Rows follow the suite's letter order and do not move when their state changes.
- A header line shows the number of updates, the last check time, **Check now**, and **Update all** when there is something to update. **Update all** is hidden while offline.
- Unreleased apps are not shown.

| App state | Main button | Also available |
| :--- | :--- | :--- |
| Not installed | Install | Details |
| Installed, current | Open | Uninstall |
| Installed, update available | Update | Open, Uninstall |
| Installed, version unknown | Open | Reinstall latest, Uninstall if Stoa can do it safely |
| Managed by pacman | Open | Shows "Managed by pacman" |
| Installed in a folder Stoa doesn't manage | Open | Shows where it is |
| Working | Progress and Cancel | — |
| Failed | Try again | Reason, open log |

Cancel is available while downloading and verifying. Once files are being replaced, the step runs to the end.

### 5.2 App page

Description, what it replaces, installed and latest version, download size, plain-text release notes, license, links to the source and full release notes, and Uninstall.

### 5.3 Install

- **Windows:** before a first install, show the choices the app's own installer offers (desktop shortcut, start at sign-in, "Open with", `lyractl` on PATH) with that installer's defaults. Pass them with `/TASKS`. Klio and Argus start at sign-in by default, so this must be visible rather than silent.
- **Linux:** install into `~/.local` without root.
- **Apps that need more setup** have a `notice` in the catalog: a short text and a link. Stoa shows it before installing and on the app page.
  - **Golem on Linux** needs a udev rule and membership of the `input` group to send keys. Stoa never runs `sudo`. It shows the warning and links to the command in Golem's README.
  - **Lyra on Windows** needs VB-CABLE. Stoa links to the steps and does not install it.

### 5.4 Update

- Check when the window opens, at most once every 6 hours, plus **Check now**. The automatic check can be turned off in the help dialog.
- If an app is running, ask first: "Rhea is running and will be closed. Unsaved recordings may be lost." Reopen it afterwards if it was running.
- **Update all** asks once, lists the running apps, and lets the user leave them out. Apps update one at a time. One failure does not stop the rest. While they run, a waiting app has **Skip** and the header has **Stop after this one**.
- Updating keeps the user's earlier installer choices and install scope.

### 5.5 Uninstall

- Ask for confirmation and state that settings and files are kept, with their location.
- **Windows:** run the app's own uninstaller.
- **Linux:** remove only files Stoa recorded and whose contents still match. List anything it leaves behind.

### 5.6 Self-update

Stoa is the last entry, **S**, in the same catalog and goes through the same checks.

- A new version shows above the list with **Update Stoa**. It is not part of **Update all**.
- It never updates itself while another app is being changed. In a queue it always comes last, because Stoa restarts afterwards.
- After the update Stoa opens again and says which version it is now. If the update failed, the old version opens and says so.
- If pacman owns it, it only reports the new version. A copy that was only unpacked, such as the Windows zip, links to the download.

### 5.7 Old `Ka*` versions

Kadex, Kapix, Karec, Kalab, Kavox and Kalux are the former names of the first six apps.

- **Windows:** the installer IDs did not change, so these show up as the renamed app with an update available. The install folder may still have the old name, so read it from the registry.
- **Linux:** old binaries sit beside the new ones. Stoa lists them as "Old version of Klio" and offers to remove the program files only.
- None of the renamed apps import data from the old names. Stoa says where the old data is and never deletes or moves it. Importing is a job for each app (see §11).

### 5.8 Keyboard and CLI

| Key | Action |
| :--- | :--- |
| `Up` / `Down` | Select an app |
| `Enter` | Run the main button, or confirm a question |
| `Right` | Show the app's details |
| `Tab` / `Shift+Tab`, `Space` | Move to any button, and press it |
| `U` / `Shift+U` | Update selected / update all |
| `Ctrl+R` | Check now |
| `?` or `F1` | Shortcuts |
| `Esc` | Back, or close the window |

`stoa` opens the window. `stoactl` is the command line, following the `lyra` / `lyractl` split. A separate console program is needed because a Windows GUI program does not print reliably to the terminal that started it.

```text
stoactl list [--json]            installed and latest versions
stoactl check                    refresh the catalog
stoactl install <app>            install the latest version
        [--choices <a,b|none>]   installer choices, on a first install on Windows
stoactl update [<app>|--all]     update one app or everything
stoactl open <app>
stoactl uninstall <app>
stoactl --version

stoa --version | --bench-startup | --screenshot <out.png> [--light] [--view <name>] [--size <w>x<h>] [--scale <n>]
```

- App names are the short ones: `klio`, `argus`, `rhea`, `enki`, `lyra`, `iris`, `golem`, `nabu`, `stoa`.
- Commands that change something ask for confirmation. `--yes` skips it, and closing a running app also needs `--close-running`.
- Exit codes: `0` success, `1` failed, `2` nothing to do or not installed, `3` network error, `4` verification failed, `64` wrong usage.

### Deferred to v0.2+

Opt-in update notifications, older versions, ARM64, importing old data, and `winget` / AUR publishing.

## 6. Catalog

### 6.1 Why not ask GitHub directly

GitHub allows 60 anonymous API requests per hour per IP address. Eight apps per check would use that up quickly on a shared connection. An access token must never ship in the app. A static file avoids both problems.

### 6.2 Format

One file at `https://aitemaa.github.io/Stoa/catalog.v1`. The first four lines are a minisign signature and the rest is the JSON it signs. Keeping both in one file means a client can never fetch a new catalog with an old signature.

```json
{
  "schema": 1,
  "serial": 1798736400,
  "generated": "2026-12-31T16:00:00Z",
  "apps": [{
    "id": "klio",
    "name": "Klio Pad",
    "letter": 0,
    "summary": "Notepad and sticky notes",
    "replaces": "Notepad, Sticky Notes",
    "license": "MIT",
    "repo": "https://github.com/Aitemaa/Klio",
    "version": "0.1.5",
    "released": "2026-12-31",
    "notes": "…",
    "version_probe": true,
    "windows": {
      "url": "https://github.com/Aitemaa/Klio/releases/download/v0.1.5/klio-0.1.5-windows-x64-setup.exe",
      "size": 2171898,
      "sha256": "…",
      "app_id": "{6034B62A-3B7C-4587-B236-F6A474C7A409}",
      "exe": "klio.exe",
      "quit": ["klio.exe", "quit"],
      "tasks": [{ "id": "startup", "label": "Start when I sign in", "hint": "Keeps the Ctrl+Alt+N hotkey ready", "default": true }]
    },
    "linux": {
      "url": "https://github.com/Aitemaa/Klio/releases/download/v0.1.5/klio-0.1.5-linux-x64.tar.gz",
      "size": 266609,
      "sha256": "…",
      "min_glibc": "2.34",
      "quit": ["klio", "quit"],
      "files": [
        { "from": "klio", "to": "bin/klio", "mode": "755" },
        { "from": "packaging/klio.desktop", "to": "share/applications/klio.desktop", "mode": "644" }
      ]
    }
  }]
}
```

- `serial` is the build time in seconds, so it always goes up without having to remember the last one.
- `letter` is the position in KARELIGNATIUS and sets the row order.
- `min_glibc` is 2.35 or lower for every app except Enki, which needs 2.36 and so does not start on Ubuntu 22.04.
- `quit` is set per system, because Argus only has it on Windows.
- `notice` is optional and set per system: `{ "text": "…", "link": "https://…" }`.
- An app may omit `windows` or `linux`. It then shows as unavailable on that system.
- Unknown fields are ignored. A higher `schema` shows "Update Stoa to continue" and leaves installed apps usable.

### 6.3 Publishing

1. The hand-written part lives in `catalog/suite.json` in the Stoa repo: names, tasks, file lists and quit commands.
2. A workflow runs every 6 hours, on demand, and when `catalog/` changes. It looks for new published releases and ignores drafts and pre-releases.
3. For each new release it downloads both files, computes SHA-256, and compares that with the digest GitHub reports.
4. It checks that every `files` entry exists in the tarball, installs each app in clean Ubuntu 22.04 and Debian 12 containers, and checks `--version` and `min_glibc`. On a Windows runner it installs and uninstalls each app silently, once with the installer's defaults and once with every task, and compares both with `tasks`.
5. The job summary shows what changed. The signing job uses a protected GitHub environment and **waits for the owner's approval**.
6. After approval it refuses a `serial` that is not newer than the live one, signs, checks the result against the built-in keys, and deploys to GitHub Pages.

An app release therefore reaches users only after these checks pass and the owner approves it.

## 7. Security

Stoa downloads programs and runs them, so this section blocks release.

| Threat | Defence |
| :--- | :--- |
| Tampered catalog or hosting | minisign signature, checked against public keys built into Stoa |
| Replaced release file | Size and SHA-256 from the signed catalog, checked before anything runs |
| Old signed catalog replayed | Refuse a `serial` lower than the highest one seen |
| Catalog pointing elsewhere | Only `https://github.com/Aitemaa/` URLs are accepted |
| Malicious archive | Extract only the listed regular files. Reject absolute paths, `..`, links and duplicates |
| File swapped after the check | Download into a private folder and keep the file locked against writes from verification until the installer has started |
| Signing key lost or leaked | A second, separate backup key. Its public half is built in from day one, and it can sign a Stoa update that drops the first key. Copies that have not updated yet still trust the leaked key |
| GitHub account taken over | Partly covered: approval needs the same account. Two-factor login with a hardware key is required |

Keys:

| Key | Where the private half lives | Used for |
| :--- | :--- | :--- |
| Main | GitHub environment secret, usable only after the owner approves | Signing every catalog |
| Backup | Password-protected file on the owner's PC until v0.1, then the two places below | Replacing the main key |

- Both are real keys from M0. There is no separate test key in a shipped build.
- Backup public key, created 2026-12-31: `RWSUeSrHogD+KlAXzuvWiTL30uFywGq/XFGgE0iUyQYMGPTTXuEJuiAu`. The main key is created with the repo.
- Before v0.1, the backup moves to two places away from GitHub: a password manager and an offline USB drive. Its password is stored apart from the USB drive.
- The backup must sign a test file that Stoa accepts before v0.1 ships. `scripts/test-key.sh <key file>` checks that, and should be run on the copy on the USB drive.
- If the backup is lost before v0.1, make a new one. After v0.1, installed copies cannot learn a new backup unless the main key still works.

Rules:

- A failed check deletes the file, reports it plainly and never offers "install anyway".
- Stoa does not run as administrator or root. If an app was installed for all users, Windows shows its own admin prompt for that app's installer.
- Stoa never runs scripts from a tarball on Linux.
- Network traffic goes only to GitHub Pages and GitHub releases, with a plain `Stoa/<version>` user agent and no identifiers.

**Known gap:** someone who can block the network can hide updates. Stoa shows the last successful check so this is visible.

## 8. Architecture (100% Pure Rust)

- **Toolchain:** Edition `2024`, `resolver = "3"`, `rust-version = "1.89"` for `File::try_lock`.
- **Workspace:**
  - `crates/stoa-core`: no dependencies. App states, version comparison, update planning, palette.
  - `crates/stoa-engine`: catalog, downloads, verification, state file, Windows and Linux backends.
  - `crates/stoa-ui`: `tiny-skia` + `ab_glyph` renderer and hit-testing, adapted from Golem.
  - `crates/stoa-app`: `stoa`, the native Win32 and Wayland window.
  - `crates/stoactl`: `stoactl`, the console program.
  - `crates/stoa-catalog`: builds and signs the catalog in CI. Not shipped to users.
- **Dependency policy:** no `cc`, `cmake`, `pkg-config`, `wayland-sys`, `webview2`, `wry`, `tauri`, `winit` or `wgpu`, enforced in CI.
- **Threads:** the UI thread never touches the network, disk installs or child processes. Jobs run one after another on their own thread and send progress over a channel. Closing the window cancels a download, but a step that replaces files is finished first. No async runtime.
- **One change at a time:** a lock file is shared by `stoa` and `stoactl`, so they cannot modify apps at the same time.

### 8.1 Main technical choices

| Need | Choice | Why |
| :--- | :--- | :--- |
| HTTPS on Windows | WinHTTP | Part of Windows, uses its certificates and proxy settings |
| HTTPS on Linux | Run the system `curl` | The common Rust TLS backends compile C code, and the pure-Rust `rustls` backend is still a pre-release |
| Signature | `minisign-verify` | Small, pure Rust, standard format |
| Archives | `tar` + `flate2` (`miniz_oxide`) | Pure Rust |
| Windows install | Each app's Inno Setup installer | Already handles upgrades, shortcuts and uninstall |
| Linux install | Stoa copies files from the catalog's list | Gives an exact uninstall and runs no shell scripts |

If `curl` is missing on Linux, Stoa says so. The catalog and every download are verified afterwards, so `curl` is not trusted for integrity.

### 8.2 Windows backend

- **Find:** `Software\Microsoft\Windows\CurrentVersion\Uninstall\{AppId}_is1` in HKCU, then HKLM. Read `DisplayVersion`, `InstallLocation` and `QuietUninstallString`. Never assume the folder name. An app counts as running when any program in its folder runs, so versions with a former name are noticed too.
- **Install:** `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG=<file>` with `/CURRENTUSER`, or `/ALLUSERS` when that is how the app was installed. Add `/TASKS` on first install only, so updates keep earlier choices. Add `/NOCLOSEAPPLICATIONS`, because otherwise a silent installer closes open apps without asking.
- **Close before updating:** use the app's quit command. Iris and Enki have none, so ask the user to close them. The same goes for versions with a former name.
- **Confirm:** success means exit code 0 **and** the registry shows the expected version.
- **Self-update:** start Stoa's own installer, exit, and let the installer reopen Stoa. The installer waits up to 30 seconds until both programs have ended. It reopens Stoa even when it fails.
- **Uninstalling Stoa itself** is left to the Windows settings, because a running program can't remove itself.

### 8.3 Linux backend

- **Find:** Stoa's own record first, then `~/.local/bin`, then `PATH`. If `pacman -Qo` reports an owner, the app is open-only.
- **Version of apps Stoa did not install:** run `<app> --version` with a 2-second limit, only when `version_probe` is true. It must be false for Lyra, because versions before 0.1.6 open the app instead of printing a version.
- **Install:** check `min_glibc`, unpack to a staging folder on the same disk, then rename files into place. A program is never missing in between. If any step fails, put the previous files back.
- **Self-update:** replace the files while Stoa runs, then start the new program in its place.
- **Desktop entries:** rewrite `Exec=` to the full path, so menus work even when `~/.local/bin` is not on `PATH`.
- **Close before updating:** use the app's quit command and wait. Iris, Enki and Argus have none on Linux, so ask the user to close them if they are open.

### 8.4 Storage

| | Windows | Linux |
| :--- | :--- | :--- |
| Settings | `%APPDATA%\stoa\settings.json` | `$XDG_CONFIG_HOME/stoa/settings.json` |
| Installed files record | Windows registry | `$XDG_DATA_HOME/stoa/installed.json` |
| Cached catalog, highest serial | `%LOCALAPPDATA%\stoa\` | `$XDG_STATE_HOME/stoa/` |
| Downloads, deleted after use | `%LOCALAPPDATA%\stoa\downloads\` | `$XDG_CACHE_HOME/stoa/downloads/` |
| Installer logs, last 10 jobs | `%LOCALAPPDATA%\stoa\logs\` | None, because no installer runs |

The cached catalog's signature is checked every time it is loaded. Without a network, Stoa still lists and opens apps.

## 9. Design & UX

- Suite `Palette::DARK` / `Palette::LIGHT` tokens verbatim, Archivo, 1 px hairlines and Lucide-style icons. Follows the OS theme, with `STOA_THEME` as an override on Linux.
- **The list is the interface.** Rows are 74 px high with 44 px icons, or 62 px and 40 px below 720 px wide. Versions, statuses and buttons line up in columns.
- Red appears only as a small dot beside "Update available" and in "Update failed".
- State is never shown by colour alone. Every state has a text label.
- Default window 880 × 695, which fits eight apps, minimum 560 × 480. The list scrolls when it does not fit. On Windows, a new window is never larger than the free part of the screen.
- Errors say what happened and what to do: "Couldn't reach GitHub. Your apps still work. Try again."
- **Brand:** icon with a split white **S**, a `#4A4A4A` column motif and a `#E8262D` focal mark. Banner in the suite's 1280 × 320 lockup, `STOA` / `HUB`.

## 10. Packaging & Distribution

- **Windows:** `stoa-<ver>-windows-x64-setup.exe` (per user, no admin prompt, new permanent `AppId`), plus zip and `SHA256SUMS.txt`. The zip version reports updates but does not update itself.
- **Linux:** `stoa-<ver>-linux-x64.tar.gz` built on Ubuntu 22.04 (glibc 2.35), with `install.sh`, desktop entry and Niri rules. The repo has a `PKGBUILD` that depends on `curl`.
- **License:** MIT. Lyra Audio is GPL-3.0, so its page shows the license and links to its source.
- The Stoa repo has to be **public** before the first release so users can reach the catalog and downloads.
- Each app's README gets a "Get the whole suite with Stoa Hub" link at launch.

## 11. Work Needed in Other Repos

All seven apps have public Windows and Linux releases as of 2026-12-31, and Nabu since 2027-01-01.

| Repo | Work | Needed for |
| :--- | :--- | :--- |
| Lyra | Ship a `.desktop` file in the tarball. `install.sh` generates it today, and Stoa does not run scripts | M1 |
| Klio, Argus, Rhea, Lyra, Iris, Enki | Decide whether to import data from the old `Ka*` folders. Klio matters most, because Kadex notes do not appear in it | Not blocking |
| Iris, Enki | Optional `quit` command for smoother updates | Not blocking |

## 12. Milestones

Each milestone ends with its acceptance checks passing on Windows and Linux.

### M0: Foundation
- Repo, CI gate for pure Rust, brand assets, baseline measurements.
- `suite.json` for all seven apps, catalog workflow, signing keys and Pages.
- **Done when** a signed catalog with all seven apps is live, a file signed by either key is accepted, and changing any byte makes verification fail.

### M1: `stoactl`
- Engine and both backends: list, check, install, update, open and uninstall.
- CI gates for `ldd` and binary size, which need a shipped binary to check.
- **Done when**, for all seven apps on both systems, install → update from the previous version → uninstall works and leaves user data untouched.
- **Done when** these cases are tested: no network, connection lost mid-download, full disk, wrong hash, bad signature, replayed catalog, unsafe archive, app running, and two Stoa processes at once.

### M2: The window
- Home, app page, progress, errors, shortcuts, light and dark, `--screenshot`, `--bench-startup`.
- **Done when** §4 budgets are met and every action works by keyboard alone.

### M3: v0.1 release
- Installer, tarball, `PKGBUILD`, self-update, README with real screenshots and measurements.
- Backup key moved to the password manager and USB drive, and tested from there.
- **Done when** Stoa updates itself from one published version to the next on a real Windows PC and on CachyOS.

## 13. Risks

| Risk | Response |
| :--- | :--- |
| SmartScreen or antivirus blocks Stoa, since it is unsigned and downloads programs | Test on a real PC in M1. Consider code signing before M3 if it is common |
| Windows warns again for apps installed through Stoa | Expected not to, since Stoa's downloads carry no "from the internet" mark. **Untested**, so check in M1 |
| Windows runners cannot keep Lyra open | Test Lyra by hand on a real PC |
| GitHub pauses scheduled workflows after 60 days without repo activity | Keep the manual trigger and run it as part of releasing an app |
| Approving catalogs becomes a chore | One approval covers every app released since the last one |

## 14. Open Decisions

1. **Code signing for Windows:** pay for it before v0.1, or launch with the SmartScreen warning.
