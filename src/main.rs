/* Copyright © SixtyFPS GmbH <info@slint-ui.com>
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[allow(clippy::all)]
mod generated_code {
    slint::include_modules!();
}
use cargo_metadata::DependencyKind;
pub use generated_code::*;
use locale::tr;

mod cargo;
mod catalog;
mod install;
mod locale;
mod rustup;
mod terminal;

use install::InstallJob;
use slint::Model;
use std::{ffi::OsString, path::PathBuf};

use crate::cargo::{CargoMessage, FeatureSettings};

const USAGE: &str = "Open a Rust project in Cargo UI

Usage: cargo ui [PATH]
       cargo ui --manifest-path PATH

PATH can be a project directory or a Cargo.toml file. Defaults to the current directory.

  -h, --help       Show this help
  -V, --version    Show the Cargo UI version";

#[derive(Debug, PartialEq)]
enum Startup {
    Open(Option<PathBuf>),
    Help,
    Version,
}

fn parse_args(args: impl IntoIterator<Item = OsString>) -> anyhow::Result<Startup> {
    let mut args = args.into_iter().peekable();
    // Cargo passes the subcommand name as the first argument to cargo-ui.
    if args.peek().is_some_and(|arg| arg == "ui") {
        args.next();
    }
    let Some(first) = args.next() else {
        return Ok(Startup::Open(None));
    };
    let startup = match first.to_str() {
        Some("-h" | "--help") => Startup::Help,
        Some("-V" | "--version") => Startup::Version,
        Some("--manifest-path" | "--") => Startup::Open(Some(
            args.next()
                .ok_or_else(|| {
                    anyhow::anyhow!("Expected a project path after {}", first.to_string_lossy())
                })?
                .into(),
        )),
        Some(flag) if flag.starts_with('-') => anyhow::bail!("Unknown option {flag}"),
        _ => Startup::Open(Some(first.into())),
    };
    anyhow::ensure!(args.next().is_none(), "Expected a single project path");
    Ok(startup)
}

fn main() -> anyhow::Result<()> {
    let project = match parse_args(std::env::args_os().skip(1)) {
        Ok(Startup::Open(project)) => project,
        Ok(Startup::Help) => {
            println!("{USAGE}");
            return Ok(());
        }
        Ok(Startup::Version) => {
            println!("cargo-ui {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Err(error) => {
            eprintln!("{error}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    let cargo_ui = CargoUI::new()?;
    slint::select_bundled_translation(locale::language())?;
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    slint::set_xdg_app_id("dev.slint.CargoUI")?;

    let cargo_worker = cargo::CargoWorker::new(&cargo_ui, project);
    catalog::bind(&cargo_ui, cargo_worker.channel.clone());
    let input_channel = cargo_worker.channel.clone();
    cargo_ui
        .global::<Catalog>()
        .on_send_input(move |line, eof| {
            let _ = input_channel.send(CargoMessage::Input((!eof).then(|| line.to_string())));
        });
    let rustup_worker = rustup::RustupWorker::new(&cargo_ui);

    cargo_ui.on_open_url(|url| {
        open::that(url.as_str()).ok();
    });
    cargo_ui.set_cargo_ui_version(env!("CARGO_PKG_VERSION").into());

    cargo_ui.set_workspace_valid(false);

    let send = {
        let channel = cargo_worker.channel.clone();
        let handle = cargo_ui.as_weak();
        move |message| {
            if channel.send(message).is_err()
                && let Some(ui) = handle.upgrade()
            {
                ui.set_status(tr("The Cargo worker stopped. Reopen Cargo UI to continue.").into());
                ui.set_is_building(false);
            }
        }
    };
    cargo_ui.on_action({
        let send = send.clone();
        let handle = cargo_ui.as_weak();
        move |action| {
            if let Some(ui) = handle.upgrade() {
                send(CargoMessage::Action {
                    action,
                    feature_settings: FeatureSettings::new(&ui),
                });
            }
        }
    });
    cargo_ui.on_cancel({
        let send = send.clone();
        move || send(CargoMessage::Cancel)
    });
    cargo_ui.on_show_open_dialog({
        let send = send.clone();
        move || send(CargoMessage::ShowOpenDialog)
    });
    cargo_ui.on_reload_manifest({
        let send = send.clone();
        move |path| send(CargoMessage::ReloadManifest(path))
    });
    cargo_ui.on_package_selected({
        let send = send.clone();
        move |name| send(CargoMessage::PackageSelected(name))
    });
    let deps = cargo_ui.global::<DependencyData>();
    deps.on_remove({
        let send = send.clone();
        move |parent_package, crate_name, kind| {
            send(CargoMessage::DependencyRemove {
                parent_package,
                crate_name,
                dep_kind: dep_kind_from_str(kind),
            })
        }
    });
    deps.on_request_upgrade({
        let send = send.clone();
        move |parent_package, crate_name, kind| {
            send(CargoMessage::DependencyUpgrade {
                parent_package,
                crate_name,
                dep_kind: dep_kind_from_str(kind),
            })
        }
    });
    deps.on_add_dependency({
        let send = send.clone();
        move |crate_name, kind| {
            send(CargoMessage::DependencyAdd {
                crate_name,
                dep_kind: dep_kind_from_str(kind),
            })
        }
    });
    let enqueue_install = {
        let cargo_channel = cargo_worker.channel.clone();
        let handle = cargo_ui.as_weak();
        move |job| {
            if let Some(ui) = handle.upgrade() {
                install::enqueue(&ui, &cargo_channel, job);
            }
        }
    };
    let installs = cargo_ui.global::<CargoInstallData>();
    installs.on_install({
        let enqueue = enqueue_install.clone();
        move |name| enqueue(InstallJob::Install(name))
    });
    installs.on_upgrade({
        let enqueue = enqueue_install.clone();
        move |name| enqueue(InstallJob::Install(name))
    });
    installs.on_uninstall({
        let enqueue = enqueue_install.clone();
        move |name| enqueue(InstallJob::Uninstall(name))
    });
    installs.on_upgrade_all({
        let handle = cargo_ui.as_weak();
        move || {
            let Some(ui) = handle.upgrade() else { return };
            let names: Vec<_> = ui
                .global::<CargoInstallData>()
                .get_crates()
                .iter()
                .filter(|item| !item.queued && !item.new_version.is_empty())
                .map(|item| item.name)
                .collect();
            for name in names {
                enqueue_install(InstallJob::Install(name));
            }
        }
    });
    cargo_ui
        .global::<CratesCompletionData>()
        .on_update_completion(move |query| send(CargoMessage::UpdateCompletion(query)));

    let result = cargo_ui.run();
    cargo_worker
        .join()
        .map_err(|_| anyhow::anyhow!("Cargo worker stopped unexpectedly"))?;
    rustup_worker
        .join()
        .map_err(|_| anyhow::anyhow!("Rustup worker stopped unexpectedly"))?;
    Ok(result?)
}

fn dep_kind_from_str(dep_kind: slint::SharedString) -> DependencyKind {
    match dep_kind.as_str() {
        "dev" => DependencyKind::Development,
        "build" => DependencyKind::Build,
        _ => DependencyKind::Normal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> anyhow::Result<Startup> {
        parse_args(args.iter().map(OsString::from))
    }

    #[test]
    fn opens_projects_directly_and_through_cargo() {
        assert_eq!(parse(&["ui"]).unwrap(), Startup::Open(None));
        let project = Startup::Open(Some("my project/Cargo.toml".into()));
        assert_eq!(parse(&["my project/Cargo.toml"]).unwrap(), project);
        assert_eq!(
            parse(&["ui", "--manifest-path", "my project/Cargo.toml"]).unwrap(),
            project
        );
    }

    #[test]
    fn handles_cli_options_without_starting_the_gui() {
        assert_eq!(parse(&["ui", "--help"]).unwrap(), Startup::Help);
        assert_eq!(parse(&["-V"]).unwrap(), Startup::Version);
        assert!(parse(&["ui", "--manifest-path"]).is_err());
        assert!(parse(&["--unknown"]).is_err());
        assert!(parse(&["first", "second"]).is_err());
    }
}
