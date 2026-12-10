use std::{
    env,
    path::Path,
    process::{Command, ExitCode},
};

fn main() -> ExitCode {
    let packaging = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let python = if cfg!(windows) { "python" } else { "python3" };
    match Command::new(python)
        .arg(packaging.join("build.py"))
        .args(env::args_os().skip(1))
        .status()
    {
        Ok(status) => ExitCode::from(status.code().unwrap_or(1) as u8),
        Err(error) => {
            eprintln!("Cargo UI packaging needs Python 3.11 or newer ({python}): {error}");
            ExitCode::FAILURE
        }
    }
}
