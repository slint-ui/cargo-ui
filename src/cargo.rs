/* Copyright © SixtyFPS GmbH <info@slint-ui.com>
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

use super::{
    Action, CargoUI, CratesCompletionData, DependencyData, DependencyNode, Diag, Feature,
    InstalledCrate,
};
use crate::locale::tr;
use anyhow::Context;
use cargo_metadata::{
    DependencyKind, Metadata, Node, PackageId, TargetKind, diagnostic::DiagnosticLevel,
    semver::Version,
};
use futures::future::{Fuse, FusedFuture, FutureExt};
use itertools::Itertools;
use serde::Deserialize;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::str::FromStr;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

#[derive(Debug)]
pub struct FeatureSettings {
    enabled_features: Vec<SharedString>,
    enable_default_features: bool,
}

#[derive(Debug)]
pub enum CargoMessage {
    Quit,
    ListCommands(PathBuf),
    CommandHelp(String, PathBuf),
    Invoke(crate::catalog::Invocation),
    Input(Option<String>),
    Action {
        action: Action,
        feature_settings: FeatureSettings,
    },
    ReloadManifest(SharedString),
    PackageSelected(SharedString),
    ShowOpenDialog,
    Cancel,
    /// Remove the dependency `.1` from package `.0`
    DependencyRemove {
        parent_package: SharedString,
        crate_name: SharedString,
        dep_kind: DependencyKind,
    },
    /// Upgrade the dependency `.1` in package `.0`
    DependencyUpgrade {
        parent_package: SharedString,
        crate_name: SharedString,
        dep_kind: DependencyKind,
    },
    DependencyAdd {
        crate_name: SharedString,
        dep_kind: DependencyKind,
    },
    Install(InstallJob),
    UpdateCompletion(SharedString),
}

pub struct CargoWorker {
    pub channel: UnboundedSender<CargoMessage>,
    worker_thread: std::thread::JoinHandle<()>,
}

impl CargoWorker {
    pub fn new(cargo_ui: &CargoUI, project: Option<PathBuf>) -> Self {
        let (channel, r) = tokio::sync::mpsc::unbounded_channel();
        let worker_thread = std::thread::spawn({
            let handle_weak = cargo_ui.as_weak();
            move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap()
                    .block_on(cargo_worker_loop(r, handle_weak, project))
            }
        });
        Self {
            channel,
            worker_thread,
        }
    }

    pub fn join(self) -> std::thread::Result<()> {
        let _ = self.channel.send(CargoMessage::Quit);
        self.worker_thread.join()
    }
}

async fn cargo_worker_loop(
    mut r: UnboundedReceiver<CargoMessage>,
    handle: slint::Weak<CargoUI>,
    project: Option<PathBuf>,
) {
    let mut manifest: Manifest = project.unwrap_or_else(|| PathBuf::from(".")).into();
    let mut metadata: Option<Metadata> = None;
    let mut crates_index: Option<crates_index::SparseIndex> = None;
    let mut package = SharedString::default();
    let mut select_opened = true;
    let mut install_queue: VecDeque<InstallJob> = VecDeque::new();
    let mut currently_installing = SharedString::default();
    let mut edit_error: Option<String> = None;

    let http_client = reqwest::Client::builder()
        .user_agent(concat!(
            "cargo-ui/",
            env!("CARGO_PKG_VERSION"),
            " (https://github.com/slint-ui/cargo-ui)"
        ))
        .build()
        .expect("failed to build HTTP client");

    let mut input_channel = None;
    let mut refresh_tools_after_run = false;
    let list_future = Fuse::terminated();
    let help_future = Fuse::terminated();
    let run_cargo_future = Fuse::terminated();
    let read_metadata_future = read_metadata(manifest.clone(), handle.clone()).fuse();
    let load_crate_index_future = load_crate_index().fuse();
    let graph_future = Fuse::terminated();
    let open_future = Fuse::terminated();
    let install_completion_future = Fuse::terminated();
    let refresh_install_list_future = refresh_install_list(handle.clone()).fuse();
    let enrich_install_list_future = Fuse::terminated();
    let process_install_future = Fuse::terminated();
    let dep_modify_future = Fuse::terminated();
    futures::pin_mut!(
        list_future,
        help_future,
        run_cargo_future,
        read_metadata_future,
        load_crate_index_future,
        graph_future,
        open_future,
        refresh_install_list_future,
        enrich_install_list_future,
        process_install_future,
        install_completion_future,
        dep_modify_future,
    );
    loop {
        let m = futures::select! {
            _ = list_future => continue,
            _ = help_future => continue,
            _ = run_cargo_future => {
                input_channel = None;
                if std::mem::take(&mut refresh_tools_after_run) {
                    enrich_install_list_future.set(Fuse::terminated());
                    refresh_install_list_future.set(refresh_install_list(handle.clone()).fuse());
                }
                continue;
            },
            res = read_metadata_future => {
                metadata = res;
                if let Some(local) = &metadata {
                    if select_opened && local.workspace_members.len() > 1
                        && let Some(opened) = local.workspace_packages().into_iter()
                            .find(|p| p.manifest_path.as_std_path() == manifest.0)
                    {
                        package = opened.name.as_str().into();
                    }
                    select_opened = false;
                    apply_metadata(local, &mut package, handle.clone());
                    graph_future.set(load_metadata(manifest.clone(), false).fuse());
                    if let Some(error) = edit_error.clone() {
                        let _ = handle.upgrade_in_event_loop(move |h| h.set_status(error.into()));
                    }
                }
                continue;
            }
            result = graph_future => {
                match result {
                    Ok(full) => {
                        apply_dependency_tree(&full, crates_index.as_ref(), &package, handle.clone());
                        metadata = Some(full);
                        if let Some(error) = edit_error.take() {
                            let _ = handle.upgrade_in_event_loop(move |h| {
                                h.global::<DependencyData>().set_tree_status(error.into());
                            });
                        }
                    }
                    Err(error) => {
                        let _ = handle.upgrade_in_event_loop(move |h| {
                            h.global::<DependencyData>().set_tree_status(error.to_string().into());
                        });
                    }
                }
                continue;
            }
            index = load_crate_index_future => {
                crates_index = index.ok();
                if let Some(full) = &metadata && full.resolve.is_some() {
                    apply_dependency_tree(full, crates_index.as_ref(), &package, handle.clone());
                }
                continue;
            }
            new_path = open_future => {
                let new_path: Option<PathBuf> = new_path;
                if let Some(path) = new_path {
                    CargoMessage::ReloadManifest(path.to_string_lossy().as_ref().into())
                } else {
                    continue;
                }
            }
            res = refresh_install_list_future =>  {
                match res {
                    Ok(list) => {
                        apply_install_list(list.clone(), &install_queue, &currently_installing, handle.clone());
                        enrich_install_list_future.set(enrich_install_list_versions(list, http_client.clone()).fuse());
                    }
                    Err(error) => report_error(&handle, format!("{} {error}", tr("Could not list installed tools."))),
                }
                continue;
            }
            list = enrich_install_list_future => {
                apply_install_list(list, &install_queue, &currently_installing, handle.clone());
                continue;
            }
            res = dep_modify_future => {
                let (edited, error) = res;
                if edited == manifest {
                    edit_error = error;
                    metadata = None;
                    graph_future.set(Fuse::terminated());
                    read_metadata_future.set(read_metadata(manifest.clone(), handle.clone()).fuse());
                }
                continue;
            }
            res = process_install_future => {
                let res: std::io::Result<()> = res;
                if let Err(error) = res {
                    report_error(&handle, error.to_string());
                }
                enrich_install_list_future.set(Fuse::terminated());
                refresh_install_list_future.set(refresh_install_list(handle.clone()).fuse());
                if let Some(job) = install_queue.pop_front() {
                    currently_installing = job.crate_name();
                    process_install_future.set(process_install(job, handle.clone()).fuse());
                } else {
                    currently_installing = Default::default();
                }
                continue;
            }
            _ = install_completion_future => { continue; }
            m = r.recv().fuse() => {
                match m {
                    None => return,
                    Some(m) => m,
                }
            }
        };

        let upgrading = matches!(m, CargoMessage::DependencyUpgrade { .. });
        match m {
            CargoMessage::Quit => return,
            CargoMessage::Action {
                action,
                feature_settings,
            } => {
                if metadata.is_some() && run_cargo_future.is_terminated() {
                    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
                    input_channel = Some(tx);
                    let cmd = project_command(&action, &feature_settings, &manifest);
                    run_cargo_future.set(
                        run_cargo(
                            format!("cargo {}", action.command),
                            cmd,
                            true,
                            rx,
                            None,
                            handle.clone(),
                        )
                        .fuse(),
                    );
                }
            }
            CargoMessage::ListCommands(dir) => {
                list_future.set(crate::catalog::discover(dir, handle.clone()).fuse())
            }
            CargoMessage::CommandHelp(name, dir) => {
                help_future.set(crate::catalog::inspect(name, dir, handle.clone()).fuse())
            }
            CargoMessage::Invoke(invocation) if run_cargo_future.is_terminated() => {
                let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
                input_channel = Some(tx);
                refresh_tools_after_run = invocation
                    .args
                    .iter()
                    .any(|a| matches!(a.as_str(), "install" | "uninstall"));
                let mut cmd = cargo_command();
                cmd.current_dir(&invocation.directory)
                    .args(invocation.args)
                    .env("CARGO_TERM_COLOR", "never");
                run_cargo_future.set(
                    run_cargo(
                        invocation.name,
                        Ok(cmd),
                        false,
                        rx,
                        invocation.created_project,
                        handle.clone(),
                    )
                    .fuse(),
                );
            }
            CargoMessage::Invoke(_) => {}
            CargoMessage::Input(line) => {
                if let Some(tx) = &input_channel {
                    let _ = tx.send(line);
                }
            }
            CargoMessage::Cancel => {
                run_cargo_future.set(Fuse::terminated());
                input_channel = None;
                if std::mem::take(&mut refresh_tools_after_run) {
                    enrich_install_list_future.set(Fuse::terminated());
                    refresh_install_list_future.set(refresh_install_list(handle.clone()).fuse());
                }
                let _ = handle.upgrade_in_event_loop(|h| {
                    h.set_status(tr("Command cancelled").into());
                    h.set_is_building(false);
                });
            }
            CargoMessage::ReloadManifest(m) => {
                edit_error = None;
                manifest = PathBuf::from(m.as_str()).into();
                package = SharedString::default();
                select_opened = true;
                metadata = None;
                graph_future.set(Fuse::terminated());
                read_metadata_future.set(read_metadata(manifest.clone(), handle.clone()).fuse());
            }
            CargoMessage::ShowOpenDialog => {
                open_future.set(show_open_dialog(manifest.clone()).fuse());
            }
            CargoMessage::PackageSelected(pkg) => {
                package = if pkg == all_packages() {
                    SharedString::default()
                } else {
                    pkg
                };
                if let Some(metadata) = &metadata {
                    apply_metadata(metadata, &mut package, handle.clone());
                    if metadata.resolve.is_some() {
                        apply_dependency_tree(
                            metadata,
                            crates_index.as_ref(),
                            &package,
                            handle.clone(),
                        );
                    }
                }
            }
            CargoMessage::DependencyRemove {
                parent_package,
                crate_name,
                dep_kind,
            }
            | CargoMessage::DependencyUpgrade {
                parent_package,
                crate_name,
                dep_kind,
            } => {
                let Some(parent) = metadata.as_ref().and_then(|m| {
                    m.workspace_packages()
                        .into_iter()
                        .find(|p| p.id.repr == parent_package.as_str())
                }) else {
                    continue;
                };
                if !dep_modify_future.is_terminated() {
                    continue;
                }
                let op = if upgrading {
                    DepModifyOp::Upgrade
                } else {
                    DepModifyOp::Remove
                };
                if let Some(dep) = parent
                    .dependencies
                    .iter()
                    .find(|d| d.name == crate_name.as_str() && d.kind == dep_kind)
                {
                    let name = if upgrading {
                        let Some(version) =
                            latest_cached_version(crates_index.as_ref(), crate_name.as_str())
                        else {
                            continue;
                        };
                        format!("{crate_name}@{version}")
                    } else {
                        crate_name.to_string()
                    };
                    let edit = DependencyEdit {
                        op,
                        name,
                        rename: dep.rename.clone(),
                        kind: dep.kind,
                        target: dep.target.as_ref().map(ToString::to_string),
                        manifest: parent.manifest_path.clone().into_std_path_buf().into(),
                    };
                    dep_modify_future.set(edit.apply(manifest.clone(), handle.clone()).fuse());
                }
            }
            CargoMessage::DependencyAdd {
                crate_name,
                dep_kind,
            } => {
                if !dep_modify_future.is_terminated() || crate_name.trim().is_empty() {
                    continue;
                }
                if let Some(parent) = metadata
                    .as_ref()
                    .and_then(|m| selected_package(m, &package))
                {
                    let edit = DependencyEdit {
                        op: DepModifyOp::Add,
                        name: crate_name.trim().to_owned(),
                        rename: None,
                        kind: dep_kind,
                        target: None,
                        manifest: parent.manifest_path.clone().into_std_path_buf().into(),
                    };
                    dep_modify_future.set(edit.apply(manifest.clone(), handle.clone()).fuse());
                }
            }
            CargoMessage::Install(job) => {
                let name = job.crate_name();
                if currently_installing == name
                    || install_queue.iter().any(|q| q.crate_name() == name)
                {
                    continue;
                }
                if process_install_future.is_terminated() {
                    currently_installing = name;
                    process_install_future.set(process_install(job, handle.clone()).fuse());
                } else {
                    install_queue.push_back(job);
                }
            }
            CargoMessage::UpdateCompletion(query) => {
                install_completion_future
                    .set(install_completion(query, http_client.clone(), handle.clone()).fuse());
            }
        }
    }
}

async fn load_crate_index() -> Result<crates_index::SparseIndex, String> {
    tokio::task::spawn_blocking(|| {
        crates_index::SparseIndex::new_cargo_default().map_err(|x| x.to_string())
    })
    .await
    .map_err(|x| x.to_string())?
}

async fn run_cargo(
    label: String,
    command: anyhow::Result<tokio::process::Command>,
    json: bool,
    input: UnboundedReceiver<Option<String>>,
    created_project: Option<PathBuf>,
    handle: slint::Weak<CargoUI>,
) {
    let name = label.clone();
    let _ = handle.upgrade_in_event_loop(move |h| {
        h.global::<crate::Catalog>()
            .set_next_manifest(Default::default());
        h.global::<crate::Catalog>().set_refresh_project(false);
        h.set_status(format!("{name} · {}", tr("running…")).into());
        h.set_is_building(true);
        h.set_diagnostics(ModelRc::new(VecModel::<Diag>::default()));
    });

    let started = std::time::Instant::now();
    let result = async {
        stream_command(command?, json, input, |line| {
            let _ = handle.upgrade_in_event_loop(move |h| {
                let model = h.get_diagnostics();
                if let Some(model) = model.as_any().downcast_ref::<VecModel<Diag>>() {
                    model.push(line);
                }
            });
        })
        .await
    }
    .await;

    let _ = handle.upgrade_in_event_loop(move |h| {
        let elapsed = started.elapsed().as_secs_f32();
        let diagnostics = h.get_diagnostics();
        let warnings = diagnostics.iter().filter(|d| d.level == 2).count();
        let errors = diagnostics.iter().filter(|d| d.level == 1).count();
        if result.as_ref().is_ok_and(|s| s.success())
            && let Some(path) = created_project.filter(|p| p.is_file())
        {
            h.global::<crate::Catalog>()
                .set_next_manifest(path.to_string_lossy().as_ref().into());
        }
        let summary = match result {
            Ok(status) if status.success() && warnings != 0 => format!(
                "{} · {warnings} {}",
                tr("Finished"),
                if warnings == 1 {
                    tr("warning")
                } else {
                    tr("warnings")
                }
            ),
            Ok(status) if status.success() => format!("{} · {elapsed:.1} s", tr("Finished")),
            Ok(_) if errors != 0 => format!(
                "{} · {errors} {}",
                tr("Failed"),
                if errors == 1 {
                    tr("error")
                } else {
                    tr("errors")
                }
            ),
            Ok(status) => format!("{} ({status})", tr("Failed")),
            Err(error) => {
                if let Some(model) = h
                    .get_diagnostics()
                    .as_any()
                    .downcast_ref::<VecModel<Diag>>()
                {
                    model.push(Diag {
                        level: 1,
                        short: format!("{error:#}").into(),
                        ..Default::default()
                    });
                }
                tr("Could not start the command").to_string()
            }
        };
        h.global::<crate::Catalog>().set_refresh_project(matches!(
            label.as_str(),
            "cargo add"
                | "cargo remove"
                | "cargo rm"
                | "cargo update"
                | "cargo generate-lockfile"
                | "cargo fix"
                | "Cargo"
        ));
        h.set_is_building(false);
        h.set_status(format!("{label} · {summary}").into());
        match label.as_str() {
            "cargo build" => h.set_build_results(summary.into()),
            "cargo check" => h.set_check_results(summary.into()),
            _ => {}
        }
    });
}

fn all_tests() -> &'static str {
    tr("All tests")
}
fn all_packages() -> &'static str {
    tr("All packages")
}

fn project_command(
    action: &Action,
    features: &FeatureSettings,
    manifest: &Manifest,
) -> anyhow::Result<tokio::process::Command> {
    let mut cmd = manifest.cargo();
    cmd.arg(action.command.as_str())
        .arg("--manifest-path")
        .arg(&manifest.0);
    if action.profile == "release" {
        cmd.arg("--release");
    }
    let mut package = action.package.as_str();
    let (owner, target) = action
        .extra
        .split_once(" / ")
        .unwrap_or(("", action.extra.as_str()));
    if !owner.is_empty() {
        package = owner;
    }
    if action.command == "run" && !target.is_empty() {
        if let Some(example) = target.strip_suffix(" (example)") {
            cmd.arg("--example").arg(example);
        } else {
            cmd.arg("--bin").arg(target);
        }
    } else if action.command == "test" && !target.is_empty() && target != all_tests() {
        cmd.arg("--test").arg(target);
    }
    if package == all_packages() {
        if action.command != "run" {
            cmd.arg("--workspace");
        }
    } else if !package.is_empty() {
        cmd.arg("--package").arg(package);
    }
    features.to_args(&mut cmd, owner);
    cmd.args(["--message-format", "json", "--color", "never"]);
    if !action.arguments.is_empty() {
        let args = shlex::split(&action.arguments)
            .context(tr("Check the quotes in the program arguments."))?;
        cmd.arg("--").args(args);
    }
    Ok(cmd)
}

async fn stream_command(
    mut cmd: tokio::process::Command,
    json: bool,
    mut input: UnboundedReceiver<Option<String>>,
    on_line: impl Fn(Diag),
) -> anyhow::Result<std::process::ExitStatus> {
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context(tr("Could not launch Cargo"))?;

    // Dropping the command future on Cancel or Quit must also stop the binary
    // launched by cargo run and any active compiler children.
    struct RunningGroup(Option<tokio::process::Child>);
    impl Drop for RunningGroup {
        fn drop(&mut self) {
            if let Some(mut child) = self.0.take()
                && let Some(id) = child.id()
            {
                #[cfg(unix)]
                {
                    use nix::{
                        sys::signal::{Signal, killpg},
                        unistd::Pid,
                    };
                    let _ = killpg(Pid::from_raw(id as i32), Signal::SIGKILL);
                }
                #[cfg(windows)]
                let _ = std::process::Command::new("taskkill")
                    .args(["/F", "/T", "/PID", &id.to_string()])
                    .output();
                let _ = child.start_kill();
                tokio::spawn(async move {
                    let _ = child.wait().await;
                });
            }
        }
    }
    let mut stdin = child.stdin.take().unwrap();
    let mut write_input = std::pin::pin!(async move {
        use tokio::io::AsyncWriteExt;
        while let Some(Some(line)) = input.recv().await {
            if stdin.write_all(line.as_bytes()).await.is_err()
                || stdin.write_all(b"\n").await.is_err()
            {
                break;
            }
        }
        drop(stdin);
    });
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let mut group = RunningGroup(Some(child));
    let mut output = std::pin::pin!(async {
        tokio::try_join!(
            read_output(stdout, json, &on_line),
            read_output(stderr, false, &on_line)
        )?;
        group.0.as_mut().unwrap().wait().await
    });
    let status = tokio::select! {
        result = &mut output => result?,
        () = &mut write_input => output.await?,
    };
    Ok(status)
}

async fn read_output(
    pipe: impl tokio::io::AsyncRead + Unpin,
    mut cargo_json: bool,
    on_line: &impl Fn(Diag),
) -> std::io::Result<()> {
    let mut reader = BufReader::new(pipe);
    let mut buffer = Vec::new();
    loop {
        // A program may flush a prompt without a newline and wait for input.
        // Keep compiler JSON records intact while making text prompts visible.
        let read = if cargo_json || buffer.is_empty() {
            let bytes = reader.fill_buf().await?;
            if bytes.is_empty() && buffer.is_empty() {
                break;
            }
            let n = bytes
                .iter()
                .position(|&b| b == b'\n')
                .map_or(bytes.len(), |i| i + 1);
            buffer.extend_from_slice(&bytes[..n]);
            reader.consume(n);
            if n > 0 && buffer.last() != Some(&b'\n') {
                continue;
            }
            n
        } else {
            match tokio::time::timeout(
                std::time::Duration::from_millis(100),
                reader.read_until(b'\n', &mut buffer),
            )
            .await
            {
                Ok(result) => result?,
                Err(_) => buffer.len(),
            }
        };
        if read == 0 && buffer.is_empty() {
            break;
        }
        let line = String::from_utf8_lossy(&buffer);
        let line = line.trim_end_matches(['\r', '\n']);
        let message = cargo_json
            .then(|| serde_json::from_str::<cargo_metadata::Message>(line).ok())
            .flatten();
        let diagnostic = match message {
            Some(cargo_metadata::Message::BuildFinished(_)) => {
                // cargo run and cargo test now forward the program's stdout,
                // which can itself contain JSON records.
                cargo_json = false;
                None
            }
            Some(message) => cargo_message_to_diag(message),
            None => Some(Diag {
                short: line.into(),
                ..Default::default()
            }),
        };
        if let Some(diagnostic) = diagnostic {
            on_line(diagnostic);
        }
        buffer.clear();
    }
    Ok(())
}

pub fn cargo_command() -> tokio::process::Command {
    let cargo = std::env::var_os("CARGO").map(PathBuf::from);
    let toolchain = std::env::var_os("RUSTUP_TOOLCHAIN");
    let source = std::env::var("RUSTUP_TOOLCHAIN_SOURCE").ok();

    // Cargo sets CARGO to its resolved executable when launching a plugin.
    // Return to the rustup proxy for an implicit toolchain so switching the
    // project directory can discover its own rust-toolchain.toml.
    if let (Some(path), Some(toolchain), Some(home)) =
        (&cargo, toolchain, std::env::var_os("RUSTUP_HOME"))
        && source.as_deref().is_some_and(|s| s != "cli" && s != "env")
        && path.parent()
            == Some(
                Path::new(&home)
                    .join("toolchains")
                    .join(toolchain)
                    .join("bin")
                    .as_path(),
            )
    {
        let mut cmd = rust_tool_command("cargo");
        cmd.env_remove("RUSTUP_TOOLCHAIN")
            .env_remove("RUSTUP_TOOLCHAIN_SOURCE")
            .env_remove("CARGO");
        return cmd;
    }
    cargo.map_or_else(|| rust_tool_command("cargo"), tokio::process::Command::new)
}

pub(crate) fn rust_tool_command(name: &str) -> tokio::process::Command {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut paths: Vec<_> = std::env::split_paths(&path).collect();
    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".cargo")));

    // Finder and other desktop launchers may omit the PATH configured by rustup.
    if let Some(bin) = cargo_home.map(|path| path.join("bin"))
        && bin.is_dir()
        && !paths.contains(&bin)
    {
        paths.push(bin);
    }

    let filename = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let executable = paths
        .iter()
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(&filename))
        .find(|path| {
            let Ok(metadata) = path.metadata() else {
                return false;
            };
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
            }
            #[cfg(not(unix))]
            metadata.is_file()
        })
        .unwrap_or_else(|| PathBuf::from(name));
    let mut command = tokio::process::Command::new(executable);
    if let Ok(path) = std::env::join_paths(paths) {
        command.env("PATH", path);
    }
    command
}

fn cargo_message_to_diag(msg: cargo_metadata::Message) -> Option<Diag> {
    match msg {
        cargo_metadata::Message::CompilerMessage(msg) => {
            let diag = Diag {
                short: msg.message.message.into(),
                expanded: msg.message.rendered.unwrap_or_default().into(),
                level: match msg.message.level {
                    DiagnosticLevel::Error => 1,
                    DiagnosticLevel::Warning => 2,
                    DiagnosticLevel::FailureNote => 3,
                    DiagnosticLevel::Note => 3,
                    DiagnosticLevel::Help => 3,
                    _ => 0,
                },
            };
            Some(diag)
        }
        cargo_metadata::Message::TextLine(line) => {
            let diag = Diag {
                short: line.into(),
                expanded: Default::default(),
                level: 0,
            };
            Some(diag)
        }
        _ => None,
    }
}

async fn load_metadata(manifest: Manifest, local_only: bool) -> anyhow::Result<Metadata> {
    let mut cmd = manifest.cargo();
    cmd.args(["metadata", "--format-version", "1", "--manifest-path"])
        .arg(&manifest.0);
    if local_only {
        cmd.arg("--no-deps");
    }
    let out = cmd
        .kill_on_drop(true)
        .output()
        .await
        .context(tr("Could not read the project with Cargo"))?;
    anyhow::ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(serde_json::from_slice(&out.stdout)?)
}

async fn read_metadata(manifest: Manifest, handle: slint::Weak<CargoUI>) -> Option<Metadata> {
    let directory = manifest
        .directory()
        .map(Path::to_owned)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    let _ = handle.upgrade_in_event_loop(move |h| {
        let c = h.global::<crate::Catalog>();
        c.set_directory(directory.to_string_lossy().as_ref().into());
        c.invoke_load_directory();
    });
    let path: SharedString = manifest.0.to_string_lossy().as_ref().into();
    let _ = handle.upgrade_in_event_loop(move |h| {
        h.set_workspace_valid(false);
        h.set_manifest_path(path);
        h.set_workspace_name(Default::default());
        h.set_workspace_description(Default::default());
        h.set_workspace_version(Default::default());
        h.set_workspace_edition(Default::default());
        h.set_cargo_version(Default::default());
        h.set_status(tr("Opening project…").into());
        h.set_packages(Default::default());
        h.set_current_package(Default::default());
        h.set_allow_package_selection(false);
        h.set_package_features(Default::default());
        h.set_has_features(false);
        h.set_extra_run(Default::default());
        h.set_extra_test(Default::default());
        h.set_build_results(Default::default());
        h.set_check_results(Default::default());
        h.global::<DependencyData>().set_package_selected(false);
        h.global::<DependencyData>().set_model(Default::default());
        h.global::<DependencyData>()
            .set_tree_status(tr("Reading dependencies…").into());
    });

    let mut version_cmd = manifest.cargo();
    version_cmd.arg("--version").kill_on_drop(true);
    let (version, result) = tokio::join!(version_cmd.output(), load_metadata(manifest, true));
    let version = version
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split_whitespace()
                .nth(1)
                .map(SharedString::from)
        })
        .unwrap_or_default();
    let status: SharedString = match &result {
        Ok(_) => tr("Project ready").into(),
        Err(e) => format!("{e:#}").into(),
    };
    let failed = result.is_err();
    let _ = handle.upgrade_in_event_loop(move |h| {
        h.set_cargo_version(version);
        if failed {
            h.global::<DependencyData>().set_tree_status(status.clone());
        }
        h.set_status(status);
    });
    result.ok()
}

fn selected_package<'a>(
    metadata: &'a Metadata,
    package: &SharedString,
) -> Option<&'a cargo_metadata::Package> {
    if package.is_empty() && metadata.workspace_members.len() == 1 {
        return Some(&metadata[&metadata.workspace_members[0]]);
    }
    metadata
        .workspace_packages()
        .into_iter()
        .find(|p| package == p.name.as_str())
}

fn apply_metadata(metadata: &Metadata, package: &mut SharedString, handle: slint::Weak<CargoUI>) {
    let mut packages = vec![SharedString::from(all_packages())];
    let mut run_target = Vec::new();
    let mut test_target = vec![SharedString::from(all_tests())];
    let mut features = Vec::new();
    let members = metadata.workspace_packages();
    if !package.is_empty() && !members.iter().any(|p| package == p.name.as_str()) {
        *package = SharedString::default();
    };

    let is_workspace = metadata.workspace_members.len() > 1;

    for p in members {
        packages.push(p.name.as_str().into());

        let is_selected = !is_workspace || package.is_empty() || package == p.name.as_str();

        if !is_selected {
            continue;
        }
        let defaults = p.features.get("default");
        features.extend(
            p.features
                .keys()
                .filter(|name| *name != "default")
                .map(|name| Feature {
                    name: if package.is_empty() && is_workspace {
                        format!("{}/{name}", p.name).into()
                    } else {
                        name.as_str().into()
                    },
                    enabled: false,
                    enabled_by_default: defaults.is_some_and(|defaults| defaults.contains(name)),
                }),
        );
        for t in &p.targets {
            let target = if package.is_empty() && is_workspace {
                format!("{} / {}", p.name, t.name)
            } else {
                t.name.to_string()
            };
            if t.kind.contains(&TargetKind::Bin) {
                run_target.push(target.into());
            } else if t.kind.contains(&TargetKind::Example)
                && t.crate_types.contains(&cargo_metadata::CrateType::Bin)
            {
                run_target.push(format!("{target} (example)").into());
            } else if t.kind.contains(&TargetKind::Test) {
                test_target.push(target.into());
            }
        }
    }
    let selected = selected_package(metadata, package);
    if let Some(default_run) = selected.and_then(|p| p.default_run.as_ref())
        && let Some(index) = run_target
            .iter()
            .position(|t: &SharedString| t.as_str() == default_run.as_str())
    {
        run_target.swap(0, index);
    }
    let name: SharedString = selected
        .map(|p| p.name.as_str())
        .or_else(|| metadata.workspace_root.file_name())
        .unwrap_or("Workspace")
        .into();
    let version: SharedString = selected
        .map(|p| p.version.to_string())
        .unwrap_or_default()
        .into();
    let description: SharedString = selected
        .and_then(|p| p.description.as_deref())
        .unwrap_or_default()
        .into();
    let edition: SharedString = selected
        .map(|p| p.edition.to_string())
        .unwrap_or_default()
        .into();
    let editable = selected.is_some();
    let pkg = selected
        .map(|p| p.name.as_str())
        .unwrap_or(all_packages())
        .into();
    let _ = handle.upgrade_in_event_loop(move |h| {
        h.set_workspace_name(name);
        h.set_workspace_version(version);
        h.set_workspace_description(description);
        h.set_workspace_edition(edition);
        h.global::<DependencyData>().set_package_selected(editable);
        h.set_allow_package_selection(is_workspace);
        h.set_packages(ModelRc::new(VecModel::from(packages)));
        h.set_current_package(pkg);
        h.set_check_results(Default::default());
        h.set_build_results(Default::default());
        h.set_extra_run(ModelRc::new(VecModel::from(run_target)));
        h.set_extra_test(ModelRc::new(VecModel::from(test_target)));
        h.set_has_features(!features.is_empty());
        h.set_enable_default_features(true);
        h.set_package_features(ModelRc::new(VecModel::from(features)));
        h.set_workspace_valid(true);
    });
}

fn apply_dependency_tree(
    metadata: &Metadata,
    crates_index: Option<&crates_index::SparseIndex>,
    package: &SharedString,
    handle: slint::Weak<CargoUI>,
) {
    let mut depgraph_tree = Vec::new();
    if let Some(resolve) = &metadata.resolve {
        let map: HashMap<_, _> = resolve.nodes.iter().map(|n| (n.id.clone(), n)).collect();
        for m in &metadata.workspace_members {
            if !package.is_empty() && package != metadata[m].name.as_str() {
                continue;
            }
            build_dep_tree(
                m,
                None,
                None,
                &mut depgraph_tree,
                &mut HashSet::new(),
                metadata,
                crates_index,
                &map,
                0,
            );
        }
    }

    let _ = handle.upgrade_in_event_loop(move |h| {
        let model = DepGraphModel::from(depgraph_tree);
        h.global::<DependencyData>()
            .set_tree_status(Default::default());
        h.global::<DependencyData>().set_model(ModelRc::new(model))
    });
}

async fn show_open_dialog(manifest: Manifest) -> Option<PathBuf> {
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_title(tr("Open the project’s Cargo.toml file"))
        .add_filter(tr("Cargo project file"), &["toml"]);
    if let Some(directory) = manifest.directory() {
        dialog = dialog.set_directory(directory);
    }
    dialog.pick_file().await.map(|file| file.path().to_owned())
}

fn latest_cached_version(index: Option<&crates_index::SparseIndex>, name: &str) -> Option<Version> {
    let entry = index?.crate_from_cache(name).ok()?;
    Version::parse(entry.highest_normal_version()?.version()).ok()
}

struct TreeNode {
    node: RefCell<DependencyNode>,
    children: Vec<TreeNode>,
}

#[allow(clippy::too_many_arguments)]
fn build_dep_tree(
    package_id: &PackageId,
    node_dep: Option<&cargo_metadata::NodeDep>,
    parent_package: Option<&cargo_metadata::Package>,
    depgraph_tree: &mut Vec<TreeNode>,
    duplicates: &mut HashSet<PackageId>,
    metadata: &Metadata,
    crates_index: Option<&crates_index::SparseIndex>,
    map: &HashMap<PackageId, &Node>,
    indentation: i32,
) {
    let package = &metadata[package_id];
    let duplicated = duplicates.contains(package_id);
    // We only consider indentation ==1 because looking up the index is a bit too slow to do for every crate
    let outdated = indentation == 1
        && package
            .source
            .as_ref()
            .is_some_and(|source| source.is_crates_io())
        && latest_cached_version(crates_index, package.name.as_str())
            .is_some_and(|latest| latest > package.version);
    let dep_kind = node_dep
        .filter(|n| {
            !n.dep_kinds
                .iter()
                .all(|c| c.kind == cargo_metadata::DependencyKind::Normal)
        })
        .map(|n| {
            n.dep_kinds
                .iter()
                .map(|c| c.kind.to_string())
                .join(" ")
                .into()
        })
        .unwrap_or_default();
    let mut node = TreeNode {
        node: DependencyNode {
            has_children: false,
            indentation,
            open: indentation != 1,
            version: package.version.to_string().into(),
            crate_name: package.name.as_str().into(),
            outdated,
            duplicated,
            dep_kind,
            // The UI can address a direct edge by package name and kind. Cargo
            // metadata may merge multiple aliases, kinds or target conditions.
            // Only offer edits when this identifies one manifest declaration.
            parent_package: parent_package
                .filter(|p| {
                    indentation == 1
                        && node_dep.is_some_and(|edge| {
                            edge.dep_kinds.len() == 1
                                && p.dependencies
                                    .iter()
                                    .filter(|dep| {
                                        dep.name == package.name.as_str()
                                            && dep.kind == edge.dep_kinds[0].kind
                                    })
                                    .count()
                                    == 1
                        })
                })
                .map(|p| p.id.repr.as_str().into())
                .unwrap_or_default(),
        }
        .into(),
        children: Default::default(),
    };

    if !duplicates.contains(package_id) {
        duplicates.insert(package_id.clone());

        for d in &map[package_id].deps {
            build_dep_tree(
                &d.pkg,
                Some(d),
                Some(package),
                &mut node.children,
                duplicates,
                metadata,
                crates_index,
                map,
                indentation + 1,
            );
        }
    }

    if !node.children.is_empty() {
        node.node.borrow_mut().has_children = true;
    }
    depgraph_tree.push(node);
}

struct DepGraphModel {
    /// path to the location in the tree
    cache: RefCell<Vec<Vec<usize>>>,
    tree: Vec<TreeNode>,
    notify: slint::ModelNotify,
}

impl From<Vec<TreeNode>> for DepGraphModel {
    fn from(tree: Vec<TreeNode>) -> Self {
        let self_ = Self {
            cache: Default::default(),
            tree,
            notify: Default::default(),
        };
        self_.relayout();
        self_
    }
}

impl DepGraphModel {
    fn get_node(&self, path: &[usize]) -> &TreeNode {
        let mut path_iter = path.iter();
        let mut node = &self.tree[*path_iter.next().unwrap()];
        for x in path_iter {
            node = &node.children[*x];
        }
        node
    }

    fn flatten_tree(path: &mut Vec<usize>, cache: &mut Vec<Vec<usize>>, nodes: &[TreeNode]) {
        for (i, n) in nodes.iter().enumerate() {
            path.push(i);
            cache.push(path.clone());
            if n.node.borrow().open {
                Self::flatten_tree(path, cache, &n.children);
            }
            let _x = path.pop();
            debug_assert_eq!(_x, Some(i));
        }
    }

    fn relayout(&self) {
        let mut cache = Vec::new();
        Self::flatten_tree(&mut Vec::new(), &mut cache, &self.tree);
        self.cache.replace(cache);
        self.notify.reset();
    }
}

impl slint::Model for DepGraphModel {
    type Data = DependencyNode;

    fn row_count(&self) -> usize {
        self.cache.borrow().len()
    }

    fn row_data(&self, row: usize) -> Option<Self::Data> {
        if row >= self.row_count() {
            None
        } else {
            let node = self.get_node(&self.cache.borrow()[row]);
            Some(node.node.borrow().clone())
        }
    }

    fn model_tracker(&self) -> &dyn slint::ModelTracker {
        &self.notify
    }

    fn set_row_data(&self, row: usize, data: Self::Data) {
        self.get_node(&self.cache.borrow()[row]).node.replace(data);
        self.relayout();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Manifest(PathBuf);

impl From<PathBuf> for Manifest {
    fn from(path: PathBuf) -> Self {
        let path = dunce::canonicalize(&path)
            .or_else(|_| std::path::absolute(&path))
            .unwrap_or(path);
        if path.is_dir() {
            let manifest = path
                .ancestors()
                .map(|dir| dir.join("Cargo.toml"))
                .find(|candidate| candidate.is_file())
                .unwrap_or_else(|| path.join("Cargo.toml"));
            Self(manifest)
        } else {
            Self(path)
        }
    }
}

impl Manifest {
    fn directory(&self) -> Option<&Path> {
        self.0.parent().filter(|path| path.is_dir())
    }

    fn cargo(&self) -> tokio::process::Command {
        let mut cmd = cargo_command();
        if let Some(directory) = self.directory() {
            cmd.current_dir(directory);
        }
        cmd
    }
}

impl FeatureSettings {
    pub fn new(ui: &CargoUI) -> Self {
        let enable_default_features = ui.get_enable_default_features();
        let enabled_features = ui
            .get_package_features()
            .iter()
            .filter_map(|feature| {
                if feature.enabled && !(feature.enabled_by_default && enable_default_features) {
                    Some(feature.name.clone())
                } else {
                    None
                }
            })
            .collect();
        Self {
            enabled_features,
            enable_default_features,
        }
    }

    fn to_args(&self, process: &mut tokio::process::Command, target_owner: &str) {
        if !self.enable_default_features {
            process.arg("--no-default-features");
        }
        let enabled = self
            .enabled_features
            .iter()
            .filter(|feature| {
                target_owner.is_empty()
                    || feature
                        .split_once('/')
                        .is_none_or(|(owner, _)| owner == target_owner)
            })
            .join(",");
        if !enabled.is_empty() {
            process.arg("--features").arg(enabled);
        }
    }
}

use crate::install::*;

async fn install_completion(
    query: SharedString,
    http: reqwest::Client,
    handle: slint::Weak<CargoUI>,
) {
    #[derive(Deserialize)]
    struct CrateMeta {
        name: String,
    }
    #[derive(Deserialize)]
    struct SearchResp {
        crates: Vec<CrateMeta>,
    }

    let mut result = Vec::<SharedString>::new();
    if query.len() >= 2 && query.is_ascii() {
        // Debounce: if another keystroke arrives within this window, the worker
        // loop drops this future before the request is sent.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        // crates.io's search is full-text over name + description and ranks by
        // popularity, so for autocomplete we ask for a generous page and then
        // restrict to crates whose *name* starts with the query.
        let request = http
            .get("https://crates.io/api/v1/crates")
            .query(&[("q", query.as_str()), ("per_page", "100")])
            .send()
            .await;
        if let Ok(resp) = request
            && let Ok(data) = resp.json::<SearchResp>().await
        {
            let lower_query = query.to_ascii_lowercase();
            result.extend(
                data.crates
                    .into_iter()
                    .filter(|c| c.name.to_ascii_lowercase().starts_with(&lower_query))
                    .take(50)
                    .map(|c| c.name.into()),
            );
        }
    }
    let _ = handle.upgrade_in_event_loop(move |ui| {
        ui.global::<CratesCompletionData>()
            .set_completions(ModelRc::from(
                Rc::new(VecModel::from(result)) as Rc<dyn Model<Data = SharedString>>
            ));
    });
}

#[derive(Debug, Clone, Copy)]
enum DepModifyOp {
    Remove,
    Add,
    Upgrade,
}

async fn enrich_install_list_versions(
    mut list: Vec<InstalledCrate>,
    http: reqwest::Client,
) -> Vec<InstalledCrate> {
    let fetches = list
        .iter()
        .filter(|cr| cr.registry)
        .map(|cr| fetch_latest_version(&cr.name, &http));
    let versions = futures::future::join_all(fetches).await;
    for (cr, latest) in list.iter_mut().filter(|cr| cr.registry).zip(versions) {
        cr.new_version = latest
            .and_then(|v| {
                (Version::from_str(&v).ok()?
                    > Version::from_str(cr.version.strip_prefix('v')?).ok()?)
                .then_some(v)
                .map(SharedString::from)
            })
            .unwrap_or_default();
    }
    list
}

async fn fetch_latest_version(name: &str, http: &reqwest::Client) -> Option<String> {
    #[derive(Deserialize)]
    struct CrateInfo {
        max_stable_version: Option<String>,
        max_version: String,
    }
    #[derive(Deserialize)]
    struct CrateResp {
        #[serde(rename = "crate")]
        krate: CrateInfo,
    }
    let url = format!("https://crates.io/api/v1/crates/{}", name);
    let resp: CrateResp = http.get(&url).send().await.ok()?.json().await.ok()?;
    Some(
        resp.krate
            .max_stable_version
            .unwrap_or(resp.krate.max_version),
    )
}

struct DependencyEdit {
    op: DepModifyOp,
    manifest: Manifest,
    name: String,
    rename: Option<String>,
    kind: DependencyKind,
    target: Option<String>,
}

impl DependencyEdit {
    fn command(&self) -> tokio::process::Command {
        let mut cmd = self.manifest.cargo();
        let remove = matches!(self.op, DepModifyOp::Remove);
        cmd.arg(if remove { "remove" } else { "add" })
            .arg("--manifest-path")
            .arg(&self.manifest.0);
        match self.kind {
            DependencyKind::Development => {
                cmd.arg("--dev");
            }
            DependencyKind::Build => {
                cmd.arg("--build");
            }
            _ => {}
        }
        if let Some(target) = &self.target {
            cmd.arg("--target").arg(target);
        }
        if !remove && let Some(alias) = &self.rename {
            cmd.arg("--rename").arg(alias);
        }
        let name = if remove {
            self.rename.as_ref().unwrap_or(&self.name)
        } else {
            &self.name
        };
        cmd.arg("--").arg(name);
        cmd
    }

    async fn apply(
        self,
        workspace: Manifest,
        handle: slint::Weak<CargoUI>,
    ) -> (Manifest, Option<String>) {
        let operation = match self.op {
            DepModifyOp::Add => tr("Adding"),
            DepModifyOp::Upgrade => tr("Updating"),
            DepModifyOp::Remove => tr("Removing"),
        };
        let progress = format!("{operation} {}…", self.name);
        let _ = handle.upgrade_in_event_loop(move |h| {
            h.global::<DependencyData>()
                .set_tree_status(progress.into())
        });

        let result = self.command().kill_on_drop(true).output().await;
        let error = match result {
            Ok(out) if out.status.success() => None,
            Ok(out) => Some(String::from_utf8_lossy(&out.stderr).trim().to_owned()),
            Err(e) => Some(e.to_string()),
        };
        // Cargo can update the manifest before dependency resolution fails.
        // Refresh from disk in both cases.
        (workspace, error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn all_packages_includes_non_default_members_and_scopes_a_named_test() {
        let manifest = Manifest(PathBuf::from("Cargo.toml"));
        let settings = FeatureSettings {
            enabled_features: vec!["app/one".into(), "lib/two".into()],
            enable_default_features: false,
        };
        let mut action = Action {
            command: "test".into(),
            package: all_packages().into(),
            extra: all_tests().into(),
            ..Default::default()
        };
        let args = |action: &Action| {
            project_command(action, &settings, &manifest)
                .unwrap()
                .as_std()
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        let all_args = args(&action);
        assert!(all_args.contains(&"--workspace".to_owned()));
        assert!(all_args.contains(&"app/one,lib/two".to_owned()));
        assert!(!all_args.contains(&"--test".to_owned()));
        action.extra = "lib / integration".into();
        let targeted_args = args(&action);
        assert!(!targeted_args.contains(&"--workspace".to_owned()));
        for pair in [
            ["--test", "integration"],
            ["--package", "lib"],
            ["--features", "lib/two"],
        ] {
            assert!(targeted_args.windows(2).any(|args| args == pair));
        }
    }

    #[tokio::test]
    async fn workspace_target_uses_project_directory_and_preserves_program_output() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        let member = root.join("app");
        fs::create_dir_all(member.join("src")).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = ['app']\nresolver = '3'",
        )
        .unwrap();
        fs::write(
            member.join("Cargo.toml"),
            "[package]\nname = 'app'\nversion = '0.1.0'\nedition = '2024'",
        )
        .unwrap();
        fs::write(
            member.join("src/main.rs"),
            r##"fn main() {
            println!("argument={}", std::env::args().nth(1).unwrap());
            println!(r#"{{"reason":"build-finished","success":true}}"#);
            eprintln!("runtime error");
            std::process::exit(7);
        }"##,
        )
        .unwrap();

        let member_manifest = Manifest::from(member.join("src"));
        assert_eq!(
            member_manifest.0,
            dunce::canonicalize(member.join("Cargo.toml")).unwrap()
        );
        let manifest = Manifest::from(root.to_path_buf());
        let metadata = load_metadata(manifest.clone(), true).await.unwrap();
        assert_eq!(metadata.workspace_packages()[0].name.as_str(), "app");

        let action = Action {
            command: "run".into(),
            extra: "app / app".into(),
            arguments: r#""a b""#.into(),
            ..Default::default()
        };
        let settings = FeatureSettings {
            enabled_features: Vec::new(),
            enable_default_features: true,
        };
        let mut cmd = project_command(&action, &settings, &manifest).unwrap();
        assert_eq!(cmd.as_std().get_current_dir(), manifest.directory());
        cmd.env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_TARGET_DIR", root.join("target"));
        let lines = RefCell::new(Vec::new());
        let status = stream_command(
            cmd,
            true,
            tokio::sync::mpsc::unbounded_channel().1,
            |line| lines.borrow_mut().push(line.short),
        )
        .await
        .unwrap();
        assert_eq!(status.code(), Some(7));
        let lines = lines.into_inner();
        for line in [
            "argument=a b",
            "runtime error",
            r#"{"reason":"build-finished","success":true}"#,
        ] {
            assert!(
                lines.iter().any(|entry| entry == line),
                "missing {line}: {lines:?}"
            );
        }
    }

    #[tokio::test]
    async fn cargo_removes_the_renamed_target_dependency_from_its_own_section() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("tool/src")).unwrap();
        fs::write(root.join("src/lib.rs"), "").unwrap();
        fs::write(root.join("tool/src/lib.rs"), "").unwrap();
        fs::write(
            root.join("tool/Cargo.toml"),
            "[package]\nname = 'tool'\nversion = '0.1.0'\nedition = '2024'",
        )
        .unwrap();
        fs::write(root.join("Cargo.toml"), "[package]\nname = 'demo'\nversion = '0.1.0'\nedition = '2024'\n[target.'cfg(unix)'.dev-dependencies]\nalias = { package='tool', path='tool' }").unwrap();

        let manifest = Manifest::from(root.to_path_buf());
        let edit = DependencyEdit {
            op: DepModifyOp::Remove,
            manifest: manifest.clone(),
            name: "tool".into(),
            rename: Some("alias".into()),
            kind: DependencyKind::Development,
            target: Some("cfg(unix)".into()),
        };
        let output = edit
            .command()
            .env("CARGO_NET_OFFLINE", "true")
            .output()
            .await
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            load_metadata(manifest, true)
                .await
                .unwrap()
                .workspace_packages()[0]
                .dependencies
                .is_empty()
        );
    }
}
