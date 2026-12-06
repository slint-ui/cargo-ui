# Cargo UI

[Documentation en français](README.fr.md)

Cargo UI is a desktop interface for Cargo, built with Rust and [Slint](https://slint.dev/). It uses the Cargo installed on your computer to work with Rust projects, dependencies, and tools. The interface supports English and French.

![Cargo UI project tab](screenshots/main.png)

## Install and open a project

Install the published version with `cargo install cargo-ui`, or download a binary from [GitHub Releases](https://github.com/slint-ui/cargo-ui/releases). To try the version from this repository, follow the build instructions below.

```sh
cargo ui
cargo ui --manifest-path ./my-project/Cargo.toml
```

You can also launch `cargo-ui` directly and use **Open project** to select a `Cargo.toml` file. To get started from scratch, select **New project**, choose a parent directory and project name, then select **Execute**. When Cargo finishes, open the new project and select **Run**.

The **Project** tab lets you build, check, run, and test the selected package. Use **Settings** to choose a target, a build profile, or Cargo features. The **Dependencies** tab shows the resolved dependency tree and offers edits for direct dependencies that can be identified in the manifest.

## Commands, tools, and toolchains

The **Commands** tab lists commands reported by `cargo --list` in the selected working directory, including aliases and installed extensions. The forms are generated from each command’s help output. Publishing defaults to a dry run. For options the form cannot represent, enter one literal argument per line in advanced mode.

The command log shows progress and accepts input. For programs that need a full terminal, use **Interactive terminal** in the advanced options. Cargo and extension output is shown in its original language.

| Dependencies | Commands |
| --- | --- |
| ![Dependency tree](screenshots/deptree.png) | ![Cargo commands](screenshots/commands.png) |

**Tools** searches crates.io and manages executables installed by Cargo. **Rust versions** lists the toolchains known to rustup and shows which toolchain is active in the startup directory.

![Installed tools](screenshots/cargo_install.png)

## Build from source

Use a current stable Rust toolchain. On Debian or Ubuntu, install the build dependencies with:

```sh
sudo apt install build-essential cmake pkg-config libfontconfig1-dev libwayland-dev libxkbcommon-dev
```

On Windows, use the Rust MSVC toolchain and the Visual Studio C++ build tools. On macOS, install the Xcode command line tools. Linux builds support Wayland and X11. The native file picker uses the desktop portal.

```sh
cargo +stable build --release --locked
cargo +stable run --locked -- ../my-project
cargo +stable install --locked --path .
```

The desktop binary is `target/release/cargo-ui` or `target/release/cargo-ui.exe` on Windows.

## Build native packages

From a Git checkout, install Python 3.11 or newer and the tools for your platform. Then run:

```sh
cargo install cargo-about --version 0.9.3 --locked --features cli
cargo dist
```

`cargo dist` builds the release executable and writes the native package to `dist/`. Packages include the application icon, metadata, and licenses. Use `--format` to select a format explicitly, and `--out-dir` to change the destination.

| Build platform | Format | Packaging tools |
| --- | --- | --- |
| Debian and Ubuntu | `deb` · `.deb` | `dpkg-dev` and `dpkg` |
| Fedora | `rpm` · `.rpm` | `rpm-build` |
| Arch and Manjaro | `arch` · `.pkg.tar.zst` | `base-devel`, run as a regular user |
| macOS Intel and Apple Silicon | `dmg` · `.app` in a `.dmg` | Apple’s `iconutil`, `codesign`, and `hdiutil` |
| Windows x64 | `nsis` · `.exe` installer | NSIS, Windows SDK, and Visual Studio C++ tools |
| FreeBSD | `freebsd` · `.pkg` | `pkg`, `cmake`, `pkgconf`, and graphics libraries |

The [packaging workflow](.github/workflows/build_binary.yaml) runs the native builds on relevant pull requests, version tags, and manual runs. The resulting packages are available as workflow artifacts. The Windows installer is unsigned and the macOS app has an ad hoc signature and is not notarized. Rust and Cargo are installed separately, for example via [rustup](https://rustup.rs/).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Before opening a pull request, run:

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Licenses

Source contributions are available under the [MIT](LICENSE-MIT) and [Apache-2.0](LICENSE-APACHE) licenses. The complete application is distributed under [GPLv3](LICENSE-GPL). The [Inter](ui/fonts/OFL.txt) and [IBM Plex Mono](ui/fonts/IBMPlexMono-OFL.txt) fonts use the SIL Open Font License.
