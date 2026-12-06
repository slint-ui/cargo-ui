/* SPDX-License-Identifier: MIT OR Apache-2.0 */

// Cargo is the source of truth for both the command list and each command's form.
use crate::locale::tr;
use crate::{
    CargoUI, Catalog, CatalogCommand, CatalogField,
    cargo::{CargoMessage, cargo_command},
};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::path::{Path, PathBuf};
use tokio::sync::mpsc::UnboundedSender;

#[derive(Debug)]
pub struct Invocation {
    pub args: Vec<String>,
    pub directory: PathBuf,
    pub name: String,
    pub created_project: Option<PathBuf>,
}

fn command_title(name: &str) -> &str {
    match name {
        "" => tr("General Cargo options"),
        "new" => tr("Create a project"),
        "init" => tr("Initialize an existing directory"),
        "run" | "r" => tr("Run the program"),
        "build" | "b" => tr("Build the project"),
        "check" | "c" => tr("Check the code"),
        "test" | "t" => tr("Run the tests"),
        "doc" | "d" => tr("Generate documentation"),
        "add" => tr("Add a dependency"),
        "remove" | "rm" => tr("Remove a dependency"),
        "search" => tr("Search for a library"),
        "info" => tr("Inspect a package"),
        "install" => tr("Install a tool"),
        "uninstall" => tr("Uninstall a tool"),
        "fmt" => tr("Format the code"),
        "clippy" => tr("Lint the code"),
        "bench" => tr("Benchmark the code"),
        "clean" => tr("Clean build files"),
        "config" => tr("Inspect configuration"),
        "fetch" => tr("Download dependencies"),
        "fix" => tr("Apply compiler suggestions"),
        "generate-lockfile" => tr("Generate Cargo.lock"),
        "help" => tr("Read the Cargo manual"),
        "locate-project" => tr("Locate the project file"),
        "login" => tr("Sign in to a registry"),
        "logout" => tr("Sign out of a registry"),
        "metadata" => tr("Export project metadata"),
        "owner" => tr("Manage package owners"),
        "package" => tr("Create a package archive"),
        "pkgid" => tr("Show a package ID"),
        "publish" => tr("Publish a package"),
        "read-manifest" => tr("Read the manifest (legacy)"),
        "report" => tr("View reports"),
        "rustc" => tr("Configure the compiler"),
        "rustdoc" => tr("Configure documentation"),
        "tree" => tr("Explore dependencies"),
        "update" => tr("Update dependencies"),
        "vendor" => tr("Copy dependencies into a directory"),
        "verify-project" => tr("Validate the manifest (legacy)"),
        "version" => tr("Show the Cargo version"),
        "yank" => tr("Yank a published version"),
        "miri" => tr("Analyze the program with Miri"),
        _ => name,
    }
}

fn command_guide(name: &str) -> &str {
    match name {
        "new" => tr(
            "Choose a parent directory and project name. Cargo creates a directory containing a starter Rust program.",
        ),
        "init" => tr(
            "Cargo initializes a Rust project in the selected directory and keeps its existing files.",
        ),
        "run" => tr("Builds and runs the program. Its output appears in the log."),
        "build" => tr("Builds the project. Build artifacts go in its target directory."),
        "check" => tr("Checks whether the code can compile and points out errors."),
        "test" => tr("Runs the project’s tests and reports which ones passed."),
        "publish" => tr(
            "Uploads a version to the registry so others can use it. Keep the dry run option selected to check the package before publishing.",
        ),
        "clean" => tr("Deletes build artifacts. Cargo recreates them on the next build."),
        "login" => {
            tr("Start the command, then send the requested token in the masked input field.")
        }
        "add" => tr("Adds a library to Cargo.toml. Enter its name, for example serde."),
        "search" => tr("Search for libraries in the registry by keyword."),
        "doc" => tr("Generates documentation for your code. Select Open in browser to read it."),
        "owner" => tr("List owners or enter an account to grant or revoke publishing rights."),
        "yank" => tr(
            "Keeps new projects from resolving this version. Existing lockfiles can continue to use it.",
        ),
        "bench" => tr("Measures the performance of this project’s benchmarks."),
        "clippy" => tr(
            "Analyzes the code and suggests improvements. Messages identify the relevant files and lines.",
        ),
        "fmt" => tr(
            "Formats Rust source code. Select the check option to report formatting differences.",
        ),
        "fetch" => tr("Downloads dependencies so you can build offline later."),
        "fix" => tr("Changes source files to apply automatic compiler suggestions."),
        "generate-lockfile" => tr("Resolves dependency versions and records them in Cargo.lock."),
        "help" => tr("Enter a command name to open its manual."),
        "info" => tr("Shows a published package’s description, version, and features."),
        "install" => tr("Builds a published tool and installs its executables for your account."),
        "uninstall" => tr("Removes this package’s installed executables from your computer."),
        "locate-project" => {
            tr("Shows the path to the Cargo.toml that Cargo uses in this directory.")
        }
        "logout" => tr("Removes the credentials stored locally for the registry."),
        "metadata" => tr("Describes packages and their dependencies in JSON for other tools."),
        "package" => tr("Creates and verifies an archive of the project for distribution."),
        "pkgid" => tr("Shows the name, version, and source that identify a package."),
        "remove" => tr("Removes a library from the project’s dependencies."),
        "report" => tr("Choose a report to review information collected during builds."),
        "rustc" | "rustdoc" => {
            tr("Passes additional arguments to the compiler or documentation generator.")
        }
        "tree" => tr("Shows the project’s dependencies as a tree."),
        "update" => tr("Finds compatible updates and records them in Cargo.lock."),
        "vendor" => {
            tr("Copies dependency sources into a directory that can be stored with the project.")
        }
        "version" => tr("Shows the Cargo version used in the selected directory."),
        "config" => tr("Inspects Cargo settings. Some subcommands require nightly Rust."),
        _ => "",
    }
}

fn field_title(command: &str, key: &str, syntax: &str) -> String {
    let title = match key {
        "" => match (command, syntax.trim_matches(|c| "<>[].".contains(c))) {
            ("new", _) => tr("New project name or path"),
            ("init", _) => tr("Directory to initialize"),
            (_, "QUERY") => tr("Search terms"),
            (_, "ARGS" | "args") => tr("Arguments for the program"),
            (_, "TESTNAME") => tr("Test name to select"),
            (_, "PATH") => tr("Directory path"),
            (_, "DEP_ID" | "DEP" | "SPEC" | "CRATE" | "CRATES") => tr("Package name"),
            (_, "COMMAND") => tr("Command to look up"),
            (_, "VERSION") => "Version",
            _ => syntax,
        },
        "--dry-run" => tr("Dry run without applying changes"),
        "--open" => tr("Open in browser"),
        "--lib" if matches!(command, "new" | "init") => tr("Create a reusable library"),
        "--bin" if matches!(command, "new" | "init") => tr("Create an executable application"),
        "--release" => tr("Optimize for release"),
        "--workspace" | "--all" => tr("Include all workspace packages"),
        "--offline" => tr("Work offline"),
        "--locked" => tr("Keep versions in Cargo.lock"),
        "--frozen" => tr("Work offline with locked versions"),
        "--name" => tr("Package name, if different from the directory"),
        "--package" => tr("Package to select"),
        "--registry" => tr("Registry name"),
        "--token" => tr("Registry access token"),
        "--manifest-path" => tr("Path to Cargo.toml"),
        "--path" => tr("Local directory"),
        "--target" => tr("Target platform"),
        "--target-dir" => tr("Build output directory"),
        "--features" => tr("Features to enable"),
        "--no-default-features" => tr("Disable default features"),
        "--all-features" => tr("Enable all features"),
        "--dev" => tr("Add as a development dependency"),
        "--build" => tr("Add as a build dependency"),
        "--list" => tr("Show the list"),
        "--check" => tr("Check without modifying files"),
        "--help" => tr("Show help"),
        "--verbose" => tr("Show more details"),
        "--quiet" => tr("Reduce output"),
        "--limit" => tr("Maximum number of results"),
        "--version" if syntax.contains('<') => tr("Package version"),
        "--version" => tr("Show version"),
        "--profile" => tr("Build profile"),
        "--edition" => tr("Rust edition"),
        "--vcs" => tr("Version control system"),
        "--bin" => tr("Program to select"),
        "--lib" => tr("Select the library"),
        "--test" => tr("Test to select"),
        "--example" => tr("Example to select"),
        "--force" => tr("Force the operation"),
        "--explain" => tr("Rust error code to explain"),
        "--jobs" => tr("Number of parallel jobs"),
        "--root" => tr("Installation directory"),
        "--color" => tr("Output colors"),
        "--debug" => tr("Use the development profile"),
        "--config" => tr("Override a Cargo setting"),
        "--no-run" => tr("Build without running"),
        "--no-fail-fast" => tr("Continue after a test fails"),
        "--doc" => tr("Test documentation examples"),
        "--keep-going" => tr("Continue after an error"),
        "--allow-dirty" => tr("Include local changes not recorded in Git"),
        "--allow-staged" => tr("Allow staged changes"),
        "--allow-no-vcs" => tr("Allow projects outside version control"),
        "--no-verify" => tr("Skip the verification build"),
        "--all-targets" => tr("Include all target types"),
        "--examples" => tr("Include examples"),
        "--bins" => tr("Include binaries"),
        "--tests" => tr("Include tests"),
        "--benches" => tr("Include benchmarks"),
        "--bench" => tr("Benchmark to select"),
        "--exclude" => tr("Package to exclude"),
        "--optional" => tr("Make this dependency optional"),
        "--no-optional" => tr("Make this dependency required"),
        "--default-features" => tr("Enable default features"),
        "--git" => tr("Git repository URL"),
        "--branch" => tr("Git branch"),
        "--rev" => tr("Git revision"),
        "--tag" => tr("Git tag"),
        "--precise" => tr("Exact version to use"),
        "--rename" => tr("Name to use in this project"),
        "--depth" => tr("Maximum tree depth"),
        "--duplicates" => tr("Show packages with multiple versions"),
        "--no-deps" => tr("Skip dependencies"),
        "--no-dedupe" => tr("Expand dependencies already shown"),
        "--prune" => tr("Hide a package from the tree"),
        "--invert" => tr("Show what depends on this package"),
        "--edges" => tr("Dependency types to show"),
        "--format" | "--output-format" => tr("Output format"),
        "--format-version" => tr("Format version"),
        "--message-format" => tr("Cargo message format"),
        "--recursive" => tr("Include package dependencies"),
        "--document-private-items" => tr("Document private items"),
        "--undo" => tr("Make this version available again"),
        "--index" => tr("Registry index URL"),
        "--add" => tr("Account to add"),
        "--remove" => tr("Account to remove"),
        "--timings" => tr("Generate a build timing report"),
        "--fix" => tr("Apply suggested fixes"),
        _ => return syntax.to_owned(),
    };
    title.to_owned()
}

fn entry(name: &str, description: &str) -> CatalogCommand {
    let guide = command_guide(name);
    CatalogCommand {
        name: name.into(),
        title: command_title(name).into(),
        description: if guide.is_empty() { description } else { guide }.into(),
    }
}

pub fn parse_commands(output: &str) -> Vec<CatalogCommand> {
    let mut list = vec![entry(
        "",
        tr("Configure Cargo or look up a Rust error code."),
    )];
    for line in output
        .lines()
        .filter(|l| l.starts_with(char::is_whitespace))
    {
        let line = line.trim();
        let (name, description) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !name.is_empty() && !description.trim().starts_with("REMOVED:") {
            list.push(entry(name, description.trim()));
        }
    }
    let first = [
        "new", "run", "check", "test", "build", "doc", "add", "search", "fmt", "clippy", "publish",
    ];
    list.sort_by_key(|cmd| {
        let name = cmd.name.as_str();
        first.iter().position(|&n| n == name).unwrap_or_else(|| {
            if cmd.description.starts_with("alias:") {
                first.len() + 2
            } else if name.is_empty() {
                first.len() + 1
            } else {
                first.len()
            }
        })
    });
    list
}

fn parse_help(command: &str, help: &str) -> (Vec<CatalogField>, Vec<CatalogCommand>) {
    let command = help
        .lines()
        .find_map(|line| line.trim().strip_prefix("Usage: cargo "))
        .and_then(|usage| usage.split_whitespace().next())
        .filter(|s| !s.starts_with(['[', '<']))
        .unwrap_or(command);
    let mut fields: Vec<CatalogField> = Vec::new();
    let mut children = Vec::new();
    let mut section = "";
    let mut previous = None;
    for line in help.lines() {
        let trimmed = line.trim();
        if !line.starts_with(' ') {
            if !trimmed.is_empty() {
                section = trimmed.strip_suffix(':').unwrap_or("");
                previous = None;
            }
            continue;
        }
        let (syntax, note) = trimmed.split_once("  ").unwrap_or((trimmed, ""));
        if section == "Commands" && !syntax.is_empty() && !line.starts_with("    ") {
            let name = syntax.split([',', ' ']).next().unwrap_or(syntax);
            children.push(entry(name, note.trim()));
            continue;
        }
        let positional = section == "Arguments" && syntax.starts_with(['[', '<']);
        let is_option =
            syntax.starts_with('-') && !line.starts_with("        ") && !section.is_empty();
        if !positional && !is_option {
            if let Some(i) = previous {
                let field: &mut CatalogField = &mut fields[i];
                if line.starts_with("        ") && !trimmed.is_empty() {
                    field.hint = format!("{} {}", field.hint, trimmed).trim().into();
                } else {
                    previous = None;
                }
            }
            continue;
        }
        let words: Vec<_> = syntax.split([',', ' ']).filter(|s| !s.is_empty()).collect();
        let flag = if positional {
            ""
        } else {
            words
                .iter()
                .find(|s| s.starts_with("--"))
                .or(words.first())
                .copied()
                .unwrap_or("")
                .split(['[', '<', '=', '.'])
                .next()
                .unwrap_or("")
        };
        let optional_value = syntax.contains("[<") || syntax.contains("[=");
        let value = positional || syntax.contains('<') || syntax.contains(" [");
        let basic = positional
            || matches!(
                (command, flag),
                ("new" | "init", "--lib" | "--name")
                    | ("publish", "--dry-run")
                    | ("doc", "--open")
                    | ("clean", "--dry-run")
                    | ("search", "--limit")
            );
        if !positional && fields.iter().any(|f| f.key == flag) {
            continue;
        }
        fields.push(CatalogField {
            title: field_title(command, flag, syntax).into(),
            placeholder: match (command, flag, positional) {
                ("new", "", true) => tr("For example, my-first-project"),
                ("init", "", true) => tr("Current working directory by default"),
                ("add" | "info" | "install" | "remove", "", true) => tr("For example, serde"),
                ("search", "", true) => tr("For example, image"),
                _ => syntax,
            }
            .into(),
            key: flag.into(),
            syntax: syntax.into(),
            hint: note.trim().into(),
            takes_value: value,
            optional_value,
            basic,
            checked: flag == "--dry-run" && command == "publish",
            trailing: positional
                && ((syntax.to_ascii_uppercase().contains("ARGS")
                    || syntax.contains("rustfmt_options"))
                    && matches!(
                        command,
                        "run" | "test" | "bench" | "rustc" | "rustdoc" | "login" | "fmt" | "clippy"
                    )),
            repeated: positional && syntax.ends_with("..."),
            secret: flag == "--token",
            ..Default::default()
        });
        previous = Some(fields.len() - 1);
    }
    for field in &mut fields {
        if let Some((_, values)) = field.hint.split_once("[possible values:")
            && let Some((values, _)) = values.split_once(']')
        {
            let mut choices = vec![SharedString::from(tr("Default value"))];
            choices.extend(values.split(',').map(|s| SharedString::from(s.trim())));
            field.choices = ModelRc::new(VecModel::from(choices));
        }
    }
    (fields, children)
}

async fn read_help(dir: &Path, args: &[&str]) -> anyhow::Result<String> {
    let mut cmd = cargo_command();
    let out = cmd
        .current_dir(dir)
        .args(args)
        .env("CARGO_TERM_COLOR", "never")
        .env("PAGER", "cat")
        .kill_on_drop(true)
        .output()
        .await?;
    anyhow::ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub async fn discover(dir: PathBuf, ui: slint::Weak<CargoUI>) {
    let result = read_help(&dir, &["--list"]).await;
    let _ = ui.upgrade_in_event_loop(move |ui| {
        let c = ui.global::<Catalog>();
        if c.get_directory().as_str() != dir.to_string_lossy() {
            return;
        }
        match result {
            Ok(text) => c.set_commands(ModelRc::new(VecModel::from(parse_commands(&text)))),
            Err(e) => {
                c.set_commands(Default::default());
                c.set_notice(format!("{} {e}", tr("Cargo could not list commands.")).into());
            }
        }
    });
}

pub async fn inspect(name: String, dir: PathBuf, ui: slint::Weak<CargoUI>) {
    let mut args: Vec<_> = name.split_whitespace().collect();
    args.push("--help");
    let result = read_help(&dir, &args).await;
    let _ = ui.upgrade_in_event_loop(move |ui| {
        let c = ui.global::<Catalog>();
        if c.get_selected().as_str() != name || c.get_directory().as_str() != dir.to_string_lossy()
        {
            return;
        }
        match result {
            Ok(help) => {
                let (mut fields, children) = parse_help(&name, &help);
                let old = c.get_fields();
                for field in &mut fields {
                    if let Some(previous) = old.iter().find(|f| f.syntax == field.syntax) {
                        field.value = previous.value;
                        field.checked = previous.checked;
                    }
                }
                c.set_raw(
                    name.split_whitespace()
                        .collect::<Vec<_>>()
                        .join("\n")
                        .into(),
                );
                c.set_fields(ModelRc::new(VecModel::from(fields)));
                c.set_children(ModelRc::new(VecModel::from(children)));
                c.set_help(help.into());
            }
            Err(error) => c.set_notice(format!("{} {error}", tr("Help unavailable.")).into()),
        }
        c.set_ready(true);
    });
}

fn arguments(
    name: &str,
    fields: impl Iterator<Item = CatalogField>,
) -> anyhow::Result<Vec<String>> {
    let mut args: Vec<String> = name.split_whitespace().map(str::to_owned).collect();
    let mut positionals = vec![];
    let mut trailing = vec![];
    for f in fields {
        let value = f.value.as_str();
        if f.key.is_empty() {
            if value.is_empty() {
                anyhow::ensure!(
                    !f.syntax.starts_with('<'),
                    "{} « {} ».",
                    tr("Fill in the field"),
                    f.title
                );
                continue;
            }
            let dest = if f.trailing {
                &mut trailing
            } else {
                &mut positionals
            };
            if f.repeated {
                dest.extend(value.lines().map(str::to_owned));
            } else {
                dest.push(value.to_owned());
            }
        } else if f.takes_value && !value.is_empty() {
            if f.syntax.contains("[=") {
                args.push(format!("{}={value}", f.key));
            } else {
                args.extend([f.key.to_string(), value.to_owned()]);
            }
        } else if f.checked && (!f.takes_value || f.optional_value) {
            args.push(f.key.to_string());
        }
    }
    args.extend(positionals);
    if !trailing.is_empty() {
        args.push("--".into());
        args.extend(trailing);
    }
    Ok(args)
}

pub fn bind(ui: &CargoUI, sender: UnboundedSender<CargoMessage>) {
    let catalog = ui.global::<Catalog>();
    catalog.on_count(|model, query| {
        let q = query.to_lowercase();
        model
            .iter()
            .filter(|c| {
                format!("{} {}", c.name, c.title)
                    .to_lowercase()
                    .contains(&q)
            })
            .count() as i32
    });
    catalog.on_matches(|text, query| text.to_lowercase().contains(&query.to_lowercase()));
    catalog.on_refresh({
        let sender = sender.clone();
        move |dir| {
            let _ = sender.send(CargoMessage::ListCommands(PathBuf::from(dir.as_str())));
        }
    });
    catalog.on_inspect({
        let sender = sender.clone();
        move |name, dir| {
            let _ = sender.send(CargoMessage::CommandHelp(
                name.to_string(),
                dir.as_str().into(),
            ));
        }
    });
    catalog.on_pick_directory({
        let handle = ui.as_weak();
        move |dir| {
            let handle = handle.clone();
            let _ = slint::spawn_local(async move {
                if let Some(folder) = rfd::AsyncFileDialog::new()
                    .set_title(tr("Choose the working directory"))
                    .set_directory(dir.as_str())
                    .pick_folder()
                    .await
                    && let Some(ui) = handle.upgrade()
                {
                    let c = ui.global::<Catalog>();
                    c.set_directory(folder.path().to_string_lossy().as_ref().into());
                    c.invoke_load_directory();
                }
            });
        }
    });
    let handle = ui.as_weak();
    catalog.on_execute(move |raw_mode, raw, terminal| {
        let Some(ui) = handle.upgrade() else { return };
        let c = ui.global::<Catalog>();
        let name = c.get_selected().to_string();
        let dir = PathBuf::from(c.get_directory().as_str());
        if !dir.is_dir() {
            c.set_notice(tr("Choose an existing working directory.").into());
            return;
        }
        let fields = c.get_fields();
        let args = if raw_mode {
            raw.lines().map(str::to_owned).collect::<Vec<_>>()
        } else {
            match arguments(&name, fields.iter()) {
                Ok(argv) => argv,
                Err(e) => {
                    c.set_notice(e.to_string().into());
                    return;
                }
            }
        };
        if terminal {
            match crate::terminal::launch(&dir, &args) {
                Ok(()) => c.set_notice(tr("The command was sent to the terminal.").into()),
                Err(error) => c.set_notice(error.to_string().into()),
            }
            return;
        }
        let created_project = (!raw_mode && matches!(name.as_str(), "new" | "init"))
            .then(|| {
                fields
                    .iter()
                    .find(|f| f.key.is_empty())
                    .map(|f| dir.join(f.value.as_str()).join("Cargo.toml"))
            })
            .flatten();
        let label = if raw_mode {
            "Cargo".to_owned()
        } else {
            format!("cargo {name}").trim().to_owned()
        };
        if sender
            .send(CargoMessage::Invoke(Invocation {
                args,
                directory: dir,
                name: label,
                created_project,
            }))
            .is_ok()
        {
            c.set_notice(Default::default());
            for (i, mut field) in fields.iter().enumerate() {
                if field.secret {
                    field.value = SharedString::default();
                    fields.set_row_data(i, field);
                }
            }
            ui.set_build_pane_visible(true);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn discovery_matches_installed_cargo_including_aliases_and_extensions() {
        let out = Command::new("cargo").arg("--list").output().unwrap();
        assert!(out.status.success());
        let output = String::from_utf8(out.stdout).unwrap();
        let parsed = parse_commands(&output);
        for line in output
            .lines()
            .filter(|l| l.starts_with("    ") && !l.contains("REMOVED:"))
        {
            let name = line.split_whitespace().next().unwrap();
            assert!(parsed.iter().any(|c| c.name == name), "{name}");
        }
    }

    #[tokio::test]
    async fn uses_the_installed_help_for_nested_commands_and_new_project_options() {
        let dir = tempfile::tempdir().unwrap();
        let help = read_help(dir.path(), &["report", "--help"]).await.unwrap();
        assert!(
            parse_help("report", &help)
                .1
                .iter()
                .any(|c| c.name == "future-incompatibilities")
        );
        let help = read_help(dir.path(), &["new", "--help"]).await.unwrap();
        let (mut fields, _) = parse_help("new", &help);
        assert!(arguments("new", fields.iter().cloned()).is_err());
        let path = fields.iter_mut().find(|f| f.key.is_empty()).unwrap();
        path.value = "dossier avec espaces".into();
        fields.iter_mut().find(|f| f.key == "--name").unwrap().value = "mon-projet".into();
        fields
            .iter_mut()
            .find(|f| f.key == "--lib")
            .unwrap()
            .checked = true;
        let vcs = fields.iter_mut().find(|f| f.key == "--vcs").unwrap();
        assert!(vcs.choices.iter().any(|v| v == "none"));
        vcs.value = "none".into();
        let args = arguments("new", fields.into_iter()).unwrap();
        let result = Command::new("cargo")
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(dir.path().join("dossier avec espaces/src/lib.rs").exists());
    }

    #[test]
    fn forwards_program_values_as_literal_arguments_after_the_separator() {
        let help = "Arguments:\n  [ARGS]...  Program arguments\n\nOptions:\n  -r, --release  Build in release mode\n";
        let (mut fields, _) = parse_help("run", help);
        fields[0].value = "--name\nJean Dupont".into();
        fields[1].checked = true;
        assert_eq!(
            arguments("run", fields.into_iter()).unwrap(),
            ["run", "--release", "--", "--name", "Jean Dupont"]
        );
    }
}
