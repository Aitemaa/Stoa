<p align="center">
  <img src="assets/banner.svg" alt="Stoa Hub: one window for the whole suite" width="100%">
</p>

**Stoa Hub** (`stoa`) will be one small window to install, update, open and remove every app in the **K · A · R · E · L · I · G · N · A · T · I · U · S** suite on **Windows 10/11** and **Linux (Wayland)**.

> **In development.** There is nothing to download yet. The signed app catalog is live, and the window and the command line work on Windows and Linux. The first release with an installer comes next. The full plan is in [docs/PRD.md](docs/PRD.md).

<p align="center">
  <img src="docs/screenshots/home-dark.png" alt="The list of apps in the dark theme, with two updates available" width="49%">
  <img src="docs/screenshots/app-light.png" alt="The page of Rhea Reel in the light theme, with its release notes and details" width="49%">
</p>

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

| Crate | Contents |
| :--- | :--- |
| `stoa-core` | Version comparison and app states |
| `stoa-engine` | Catalog, downloads, verification, installing and removing |
| `stoa-ui` | Drawing, and what each click and key does |
| `stoa-app` | The window: `stoa` |
| `stoactl` | The command line |
| `stoa-catalog` | Building and signing the catalog in CI |

## License

[MIT](LICENSE). Each app has its own license. Lyra Audio is GPL-3.0 and the others are MIT.
