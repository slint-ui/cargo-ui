/* SPDX-License-Identifier: MIT OR Apache-2.0 */

// Some Cargo extensions need a real terminal (full-screen tools and raw key input).
use crate::cargo::cargo_command;
use crate::locale::tr;
use anyhow::Context;
use std::path::Path;

pub fn launch(dir: &Path, args: &[String]) -> anyhow::Result<()> {
    let mut cargo = cargo_command().into_std();
    cargo.current_dir(std::path::absolute(dir)?).args(args);
    launch_platform(cargo)
}

#[cfg(windows)]
fn launch_platform(mut cargo: std::process::Command) -> anyhow::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x10;
    cargo
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
        .context(tr("Opening the Windows console"))?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn launch_platform(cargo: std::process::Command) -> anyhow::Result<()> {
    use std::{
        io::Write,
        os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    };
    let mut file = tempfile::Builder::new()
        .prefix("cargo-ui-")
        .suffix(".command")
        .tempfile()?;
    let quote = |s: &std::ffi::OsStr| -> anyhow::Result<Vec<u8>> {
        Ok(shlex::bytes::try_quote(s.as_bytes())?.into_owned())
    };
    writeln!(file, "#!/bin/sh\nrm -f -- \"$0\"")?;
    file.write_all(b"cd ")?;
    file.write_all(&quote(
        cargo
            .get_current_dir()
            .context(tr("Working directory missing"))?
            .as_os_str(),
    )?)?;
    writeln!(file, " || exit 1")?;
    for (key, value) in cargo.get_envs() {
        if let Some(value) = value {
            file.write_all(b"export ")?;
            file.write_all(key.as_bytes())?;
            file.write_all(b"=")?;
            file.write_all(&quote(value)?)?;
        } else {
            file.write_all(b"unset ")?;
            file.write_all(key.as_bytes())?;
        }
        writeln!(file)?;
    }
    file.write_all(b"exec ")?;
    file.write_all(&quote(cargo.get_program())?)?;
    for arg in cargo.get_args() {
        file.write_all(b" ")?;
        file.write_all(&quote(arg)?)?;
    }
    writeln!(file)?;
    file.as_file()
        .set_permissions(std::fs::Permissions::from_mode(0o700))?;
    let (_, path) = file.keep()?;
    let result = std::process::Command::new("open")
        .args(["-a", "Terminal"])
        .arg(&path)
        .status();
    if !result.is_ok_and(|s| s.success()) {
        let _ = std::fs::remove_file(path);
        anyhow::bail!(tr("Could not open Terminal."));
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn launch_platform(cargo: std::process::Command) -> anyhow::Result<()> {
    use std::{io::ErrorKind, process::Command};
    for (terminal, separator) in [
        ("xdg-terminal-exec", None),
        ("x-terminal-emulator", Some("-e")),
        ("konsole", Some("-e")),
        ("gnome-terminal", Some("--")),
        ("xfce4-terminal", Some("-x")),
        ("xterm", Some("-e")),
    ] {
        let mut cmd = Command::new(terminal);
        if let Some(s) = separator {
            cmd.arg(s);
        }
        // A terminal server may ignore the working directory of its launcher.
        // Pass the path and command as arguments to a portable shell script.
        cmd.args([
            "sh",
            "-c",
            "cd \"$1\" || exit 1; shift; exec \"$@\"",
            "cargo-ui",
        ])
        .arg(
            cargo
                .get_current_dir()
                .context(tr("Working directory missing"))?,
        )
        .arg("env");
        for key in ["RUSTUP_TOOLCHAIN", "RUSTUP_TOOLCHAIN_SOURCE", "CARGO"] {
            cmd.args(["-u", key]);
        }
        for key in [
            "PATH",
            "CARGO_HOME",
            "RUSTUP_HOME",
            "RUSTUP_TOOLCHAIN",
            "RUSTUP_TOOLCHAIN_SOURCE",
            "CARGO",
        ] {
            let value = match cargo.get_envs().find(|(k, _)| *k == key) {
                Some((_, value)) => value.map(std::ffi::OsStr::to_owned),
                None => std::env::var_os(key),
            };
            if let Some(value) = value {
                let mut assignment = std::ffi::OsString::from(key);
                assignment.push("=");
                assignment.push(value);
                cmd.arg(assignment);
            }
        }
        match cmd.arg(cargo.get_program()).args(cargo.get_args()).spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                return Ok(());
            }
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        }
    }
    anyhow::bail!(tr(
        "No terminal emulator found. You can still use the built-in log."
    ))
}
