# Changelog

## Unreleased

- Add a redesigned workspace, a new application icon and guided project creation.
- Use the system language to select English or French for the interface.
- Discover Cargo commands, aliases and extensions from the active CLI. Generate forms from their help, with argument and interactive terminal modes for extensions.
- Run Cargo commands in the selected project, show exit status and stream diagnostics and program output.
- Use Cargo to edit dependencies and track installations, updates and failures in the tool library.
- Build with Rust 2024 and Slint 1.19.1. Include the lockfile for reproducible builds.
- Build desktop packages for Debian, Fedora, Arch, Windows, macOS and FreeBSD with `cargo dist`.

## [0.3.3] - 2023-05-04

 * Update dependencies
 * Run the index update in a thread

## [0.3.2] - 2022-05-10

 * Fix auto-completion in the install and add dependency line edit
 * Disable/hide widgets under panes so hidden widget don't get the focus.
 * Upate dependencies

## [0.3.1] - 2022-02-10

 * On windows in release mode, don't open a console (use the `windows_subsystem = "windows"`)
 * Updated dependencies and edition
 * Use `rfd` for the file dialog on every platform

## [0.3.0] - 2021-10-22

 * added an "Install" tab to manage crates installed with `cargo install`
 * show outdated dependency in the dependency tree
 * added buttons to update/remove/add dependencies

[0.3.0]: https://github.com/slint-ui/cargo-ui/releases/tag/v0.3.0
[0.3.1]: https://github.com/slint-ui/cargo-ui/releases/tag/v0.3.1
[0.3.2]: https://github.com/slint-ui/cargo-ui/releases/tag/v0.3.2
[0.3.3]: https://github.com/slint-ui/cargo-ui/releases/tag/v0.3.3
