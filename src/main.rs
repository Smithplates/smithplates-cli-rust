use clap::{Arg, Command, value_parser};
use serde_json::Value;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args = Command::new("smithplates-cli-rust")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Generate cli.rs from a Smithy 2.0 JSON projection on stdin")
        .arg(path_arg("settings", "FILE").help("JSON settings selecting one service"))
        .arg(path_arg("output", "DIR").help("Directory for cli.rs"))
        .get_matches();
    let settings = args.get_one::<PathBuf>("settings").unwrap();
    let output = args.get_one::<PathBuf>("output").unwrap();
    match run(settings, output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("smithplates-cli-rust: {error}");
            ExitCode::FAILURE
        }
    }
}

fn path_arg(name: &'static str, value: &'static str) -> Arg {
    Arg::new(name)
        .long(name)
        .value_name(value)
        .value_parser(value_parser!(PathBuf))
        .required(true)
}

fn run(settings: &Path, output: &Path) -> Result<(), String> {
    let bytes = fs::read(settings).map_err(|e| format!("settings {}: {e}", settings.display()))?;
    let settings: Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("settings {}: {e}", settings.display()))?;
    let model: Value = serde_json::from_reader(io::stdin().lock())
        .map_err(|e| format!("projected model on stdin: {e}"))?;
    let source = smithplates_cli_rust::generate(&model, &settings)?;
    publish(output, source.as_bytes()).map_err(|e| format!("output {}: {e}", output.display()))
}

fn publish(output: &Path, bytes: &[u8]) -> io::Result<()> {
    let output = std::path::absolute(output)?;
    for dir in output.ancestors().collect::<Vec<_>>().into_iter().rev() {
        match fs::symlink_metadata(dir) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                return Err(io::Error::other(format!(
                    "{} must be a directory, refusing links",
                    dir.display()
                )));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => fs::create_dir(dir)?,
            Err(e) => return Err(e),
        }
    }
    let target = output.join("cli.rs");
    match fs::symlink_metadata(&target) {
        Ok(meta) if !meta.is_file() => {
            return Err(io::Error::other("cli.rs must be a regular file"));
        }
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut file = tempfile::NamedTempFile::new_in(&output)?;
    file.write_all(bytes)?;
    file.persist(target)?;
    Ok(())
}
