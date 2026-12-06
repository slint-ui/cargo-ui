/* Copyright © SixtyFPS GmbH <info@slint-ui.com>
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use crate::cargo::{CargoMessage, cargo_command};
use crate::locale::tr;
use crate::{CargoInstallData, CargoUI, InstalledCrate};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::collections::VecDeque;
use std::io;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc::UnboundedSender;

#[derive(Debug, Clone)]
pub enum InstallJob {
    Install(SharedString),
    Uninstall(SharedString),
}

impl InstallJob {
    fn spec(&self) -> &str {
        match self {
            Self::Install(spec) | Self::Uninstall(spec) => spec.as_str().trim(),
        }
    }

    pub fn crate_name(&self) -> SharedString {
        self.spec().split('@').next().unwrap_or_default().into()
    }
}

pub fn enqueue(ui: &CargoUI, channel: &UnboundedSender<CargoMessage>, job: InstallJob) {
    let data = ui.global::<CargoInstallData>();
    let name = job.crate_name();
    if name.is_empty()
        || name.starts_with('-')
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        data.set_notice(tr("Enter a tool name, followed by @version if needed.").into());
        data.set_notice_error(true);
        return;
    }

    let crates = data.get_crates();
    let existing = crates.iter().enumerate().find(|(_, c)| c.name == name);
    if existing.as_ref().is_some_and(|(_, c)| c.queued) {
        return;
    }
    if channel.send(CargoMessage::Install(job)).is_err() {
        data.set_notice(tr("The Cargo worker is unavailable.").into());
        data.set_notice_error(true);
        return;
    }
    if let Some((index, mut c)) = existing {
        c.queued = true;
        crates.set_row_data(index, c);
    } else if let Some(model) = crates.as_any().downcast_ref::<VecModel<InstalledCrate>>() {
        model.push(InstalledCrate {
            name,
            queued: true,
            ..Default::default()
        });
    }
}

fn parse_installed(output: &str) -> io::Result<Vec<InstalledCrate>> {
    let mut list: Vec<InstalledCrate> = Vec::new();
    for line in output.lines().filter(|line| !line.trim().is_empty()) {
        if line.starts_with(char::is_whitespace) {
            if let Some(entry) = list.last_mut() {
                if !entry.binaries.is_empty() {
                    entry.binaries.push_str(", ");
                }
                entry.binaries.push_str(line.trim());
            }
            continue;
        }
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Unexpected cargo install --list entry: {line}"),
            )
        };
        let mut fields = line
            .strip_suffix(':')
            .ok_or_else(invalid)?
            .split_whitespace();
        let name = fields.next().ok_or_else(invalid)?;
        let version = fields
            .next()
            .filter(|v| v.starts_with('v'))
            .ok_or_else(invalid)?;
        list.push(InstalledCrate {
            name: name.into(),
            version: version.into(),
            registry: fields.next().is_none(), // Git and path packages include a source after their version.
            ..Default::default()
        });
    }
    Ok(list)
}

pub async fn refresh_install_list(
    _handle: slint::Weak<CargoUI>,
) -> io::Result<Vec<InstalledCrate>> {
    let output = cargo_command()
        .args(["install", "--list", "--color", "never"])
        .kill_on_drop(true)
        .output()
        .await?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "cargo install --list {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    parse_installed(&String::from_utf8_lossy(&output.stdout))
}

pub fn report_error(handle: &slint::Weak<CargoUI>, message: String) {
    let _ = handle.upgrade_in_event_loop(move |ui| {
        let data = ui.global::<CargoInstallData>();
        data.set_notice(message.into());
        data.set_notice_error(true);
        data.set_list_ready(true);
    });
}

pub async fn process_install(job: InstallJob, handle: slint::Weak<CargoUI>) -> io::Result<()> {
    let action = match job {
        InstallJob::Install(_) => "install",
        InstallJob::Uninstall(_) => "uninstall",
    };
    let name = job.crate_name();
    let mut child = cargo_command()
        .args([action, "--color", "never", "--", job.spec()])
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| io::Error::new(e.kind(), format!("cargo {action} {name}: {e}")))?;
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut stderr = BufReader::new(child.stderr.take().unwrap()).lines();
    let (mut output_open, mut errors_open) = (true, true);
    let mut last_line = String::new();
    while output_open || errors_open {
        let line = tokio::select! {
            line = stdout.next_line(), if output_open => { let line = line?; output_open = line.is_some(); line }
            line = stderr.next_line(), if errors_open => { let line = line?; errors_open = line.is_some(); line }
        };
        if let Some(line) = line.filter(|s| !s.trim().is_empty()) {
            last_line.clone_from(&line);
            let name = name.clone();
            let _ = handle.upgrade_in_event_loop(move |ui| {
                let crates = ui.global::<CargoInstallData>().get_crates();
                if let Some((index, mut c)) =
                    crates.iter().enumerate().find(|(_, c)| c.name == name)
                {
                    c.queued = true;
                    c.status = line.trim().into();
                    crates.set_row_data(index, c);
                }
            });
        }
    }
    let status = child.wait().await?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "cargo {action} {name} ({status}) · {}",
            last_line.trim()
        )));
    }
    let _ = handle.upgrade_in_event_loop(move |ui| {
        let data = ui.global::<CargoInstallData>();
        data.set_notice(
            format!(
                "{name} {}.",
                if action == "install" {
                    tr("installed")
                } else {
                    tr("uninstalled")
                }
            )
            .into(),
        );
        data.set_notice_error(false);
    });
    Ok(())
}

pub fn apply_install_list(
    mut list: Vec<InstalledCrate>,
    queue: &VecDeque<InstallJob>,
    active: &SharedString,
    handle: slint::Weak<CargoUI>,
) {
    for name in std::iter::once(active.clone())
        .chain(queue.iter().map(InstallJob::crate_name))
        .filter(|n| !n.is_empty())
    {
        if let Some(c) = list.iter_mut().find(|c| c.name == name) {
            c.queued = true;
        } else {
            list.push(InstalledCrate {
                name,
                queued: true,
                ..Default::default()
            });
        }
    }
    let _ = handle.upgrade_in_event_loop(move |ui| {
        let data = ui.global::<CargoInstallData>();
        let old = data.get_crates();
        for c in list.iter_mut().filter(|c| c.queued) {
            if let Some(previous) = old.iter().find(|p| p.name == c.name && p.queued) {
                c.status = previous.status;
            }
        }
        data.set_updates_available(list.iter().any(|c| !c.new_version.is_empty() && !c.queued));
        data.set_crates(ModelRc::new(VecModel::from(list)));
        data.set_list_ready(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_packages_keep_binaries_and_source() {
        let list = parse_installed(
            "alpha v1.2.3:\n    a\n    b\nbeta v0.2.0 (/my tools/beta):\n    beta\n",
        )
        .unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].binaries, "a, b");
        assert!(list[0].registry);
        assert_eq!(list[1].version, "v0.2.0");
        assert!(!list[1].registry);
        assert!(parse_installed("unexpected line").is_err());
    }
}
