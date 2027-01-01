<p align="center">
  <img src="assets/banner.svg" alt="Stoa Hub: one window for the whole suite" width="100%">
</p>

**Stoa Hub** (`stoa`) is one small window to install, update, open and remove every app in the **K · A · R · E · L · I · G · N · A · T · I · U · S** suite on **Windows 10/11** and **Linux (Wayland)**.

<p align="center">
  <img src="docs/screenshots/home-dark.png" alt="The list of apps in the dark theme, with two updates available" width="49%">
  <img src="docs/screenshots/app-light.png" alt="The page of Rhea Reel in the light theme, with its release notes and details" width="49%">
</p>

## Install

**Windows:** run `stoa-<version>-windows-x64-setup.exe` from the [latest release](https://github.com/Aitemaa/Stoa/releases/latest). It installs for your user only and never asks for admin rights. The installer isn't signed yet, so Windows may show a SmartScreen warning: choose **More info**, then **Run anyway**.

**Linux:** download `stoa-<version>-linux-x64.tar.gz` from the [latest release](https://github.com/Aitemaa/Stoa/releases/latest), then:

```sh
tar -xzf stoa-*-linux-x64.tar.gz
./stoa-*-linux-x64/install.sh
```

This needs glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36), a Wayland desktop and `curl`. It installs into `~/.local` without root. `install.sh --uninstall` removes it again.

**Arch and CachyOS:** to let pacman manage Stoa instead, build the package from this repo:

```sh
cd packaging/arch && makepkg -si
```

`SHA256SUMS.txt` in each release has the checksums. The Niri window rule is in [`packaging/niri`](packaging/niri/stoa.kdl).

## Use

Every app has one main button: **Install**, **Update** or **Open**. The `…` menu and the app's page hold the rest. Everything also works with the keyboard, and `?` shows the keys.

- Stoa looks for new versions when it opens, at most once every 6 hours. You can turn that off in the `?` dialog.
- It asks before it closes a running app. Uninstalling keeps the app's settings and files.
- It updates itself too. A copy from the zip, or one that pacman manages, only says that there is a new version.
- It uses the network only to read the catalog and to download from GitHub. It sends no identifiers.

The same things work in a terminal:

```sh
stoactl list
stoactl install klio
stoactl update --all
```

| | Measured with 0.1.0 |
| :--- | :--- |
| Download | 1.4 MB on Linux |
| Window on screen | about 30 ms after starting, on Linux |
| Memory of its own | under 2 MB on Linux, about 7 MB on Windows |
| Processor use while idle | none |

## Apps

| App | What it does |
| :--- | :--- |
| [Klio Pad](https://github.com/Aitemaa/Klio) | Notepad and sticky notes |
| [Argus Snap](https://github.com/Aitemaa/Argus) | Screenshots, annotation and OCR |
| [Rhea Reel](https://github.com/Aitemaa/Rhea) | Instant replay and clip recorder |
| [Enki Darkroom](https://github.com/Aitemaa/Enki) | Photo editor |
| [Lyra Audio](https://github.com/Aitemaa/Lyra) | Soundboard and voice changer |
| [Iris Loupe](https://github.com/Aitemaa/Iris) | Image viewer |
| [Golem Macro](https://github.com/Aitemaa/Golem) | Keyboard and mouse macros |
| [Nabu Files](https://github.com/Aitemaa/Nabu) | File manager for people and agents |

## The catalog

Stoa only installs what is listed in a signed catalog at `https://aitemaa.github.io/Stoa/catalog.v1`. Every 6 hours a [workflow](.github/workflows/catalog.yml):

1. Finds the latest release of each app and checks its files against GitHub's checksums.
2. Installs and starts every app on Ubuntu 22.04 and Debian 12, and installs and removes every app on Windows.
3. Waits for the owner's approval, then signs the catalog and puts it online.

Anyone can check the live catalog against the [public keys](catalog/keys) in this repo:

```sh
curl -O https://aitemaa.github.io/Stoa/catalog.v1
cargo run -p stoa-catalog -- verify catalog.v1
```

To add an app or change how one is installed, edit [`catalog/suite.json`](catalog/suite.json).

## Development

Needs Rust 1.89 or newer. No C compiler or system libraries are required.

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

To try the window or the command line (Linux needs `curl`):

```sh
cargo run --release -p stoa-app
cargo run --release -p stoactl -- list
```

Both change the apps on your own computer when you install, update or uninstall something. To only look at the window, draw it with sample data into a picture:

```sh
cargo run --release -p stoa-app -- --screenshot home.png --view home
```

The scripts in [`scripts`](scripts) install and remove every app, so leave those to [CI](.github/workflows/ci.yml) or a container.

To release a version, set it in `Cargo.toml` and `packaging/arch/PKGBUILD`, run `scripts/licenses.py` if a dependency changed, and push the tag `v<version>`. The [release workflow](.github/workflows/release.yml) builds and publishes it. Installed copies see it once the catalog is approved.

| Crate | Contents |
| :--- | :--- |
| `stoa-core` | Version comparison and app states |
| `stoa-engine` | Catalog, downloads, verification, installing and removing |
| `stoa-ui` | Drawing, and what each click and key does |
| `stoa-app` | The window: `stoa` |
| `stoactl` | The command line |
| `stoa-catalog` | Building and signing the catalog in CI |

## License

[MIT](LICENSE). What Stoa includes from others is in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt). Each app has its own license. Lyra Audio is GPL-3.0 and the others are MIT.
