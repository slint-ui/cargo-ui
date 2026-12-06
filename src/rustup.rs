/* Copyright © SixtyFPS GmbH <info@slint-ui.com>
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use crate::locale::tr;
use crate::{CargoUI, RustupData, Toolchain};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::io;
use tokio::sync::mpsc::UnboundedSender;

enum RustupMessage {
    Refresh,
    Quit,
}

pub struct RustupWorker {
    channel: UnboundedSender<RustupMessage>,
    worker_thread: std::thread::JoinHandle<()>,
}

impl RustupWorker {
    pub fn new(ui: &CargoUI) -> Self {
        let (channel, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let handle = ui.as_weak();
        let worker_thread = std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    loop {
                        tokio::select! {
                            () = refresh_toolchains(handle.clone()) => {},
                            message = rx.recv() => match message {
                                Some(RustupMessage::Refresh) => continue,
                                _ => break,
                            }
                        }
                        if !matches!(rx.recv().await, Some(RustupMessage::Refresh)) {
                            break;
                        }
                    }
                });
        });
        let sender = channel.clone();
        ui.global::<RustupData>().on_refresh(move || {
            let _ = sender.send(RustupMessage::Refresh);
        });
        Self {
            channel,
            worker_thread,
        }
    }

    pub fn join(self) -> std::thread::Result<()> {
        let _ = self.channel.send(RustupMessage::Quit);
        self.worker_thread.join()
    }
}

/// Verbose rustup listings include a path, and may mark a toolchain as both active and default.
fn parse_toolchain(line: &str) -> Option<Toolchain> {
    if line.trim().is_empty() || line.trim() == "no installed toolchains" {
        return None;
    }
    let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let rest = rest.trim_start();
    let (flags, path) = rest
        .strip_prefix('(')
        .and_then(|r| r.split_once(')'))
        .unwrap_or(("", rest));
    Some(Toolchain {
        name: name.into(),
        path: path.trim().into(),
        default: flags.split(',').any(|f| f.trim() == "default"),
        active: flags.split(',').any(|f| f.trim() == "active"),
    })
}

async fn rustup(args: &[&str]) -> io::Result<String> {
    let output = crate::cargo::rust_tool_command("rustup")
        .args(args)
        .kill_on_drop(true)
        .output()
        .await?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(io::Error::other(format!(
            "{} · {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )))
    }
}

async fn refresh_toolchains(handle: slint::Weak<CargoUI>) {
    let _ = handle.upgrade_in_event_loop(|ui| {
        ui.set_toolchains_available(false);
        ui.global::<RustupData>().set_error("".into());
    });
    let listing = rustup(&["toolchain", "list", "--verbose"]).await;
    let mut chains = Vec::new();
    let mut error = String::new();
    let mut active_name = None;
    let (mut compiler, mut cargo) = (String::new(), String::new());
    match listing {
        Ok(out) => {
            chains = out.lines().filter_map(parse_toolchain).collect();
            if let Some(active) = chains.iter().find(|t| t.active) {
                let rustc_args = ["run", active.name.as_str(), "rustc", "--version"];
                let cargo_args = ["run", active.name.as_str(), "cargo", "--version"];
                let (rustc_ver, cargo_ver) = tokio::join!(rustup(&rustc_args), rustup(&cargo_args));
                compiler = rustc_ver.unwrap_or_else(|_| tr("Compiler unavailable").into());
                cargo = cargo_ver.unwrap_or_else(|_| tr("Cargo unavailable").into());
                active_name = Some(active.name.clone());
            }
        }
        Err(e) => error = format!("{} {e}", tr("Could not read toolchains from rustup.")),
    }
    let _ = handle.upgrade_in_event_loop(move |ui| {
        let data = ui.global::<RustupData>();
        data.set_error(error.into());
        data.set_active_name(active_name.unwrap_or_default());
        data.set_compiler_version(compiler.into());
        data.set_cargo_version(cargo.into());
        ui.set_toolchains(ModelRc::new(VecModel::from(chains)));
        ui.set_toolchains_available(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_combined_flags_and_custom_paths() {
        let active = parse_toolchain(
            "stable-x86_64-pc-windows-msvc (active, default) C:\\Some Tools\\stable",
        )
        .unwrap();
        assert!(active.active && active.default);
        assert_eq!(active.path, "C:\\Some Tools\\stable");
        let custom = parse_toolchain("custom /opt/builds/tool chain").unwrap();
        assert!(!custom.active && !custom.default);
        assert_eq!(custom.path, "/opt/builds/tool chain");
        assert!(parse_toolchain("no installed toolchains").is_none());
    }
}
