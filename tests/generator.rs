use serde_json::{Value, json};
use smithplates_cli_rust::generate;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::tempdir;

const MODEL: &str = include_str!("../example/model.json");
const SETTINGS: &str = include_str!("../example/settings.json");
const KINDS: &str = include_str!("fixtures/kinds.json");

fn invoke(model: &str, settings: &str, output: &Path) -> Output {
    let dir = tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let stdin = dir.path().join("projection.json");
    fs::write(&path, settings).unwrap();
    fs::write(&stdin, model).unwrap();
    Command::new(env!("CARGO_BIN_EXE_smithplates-cli-rust"))
        .arg("--settings")
        .arg(path)
        .arg("--output")
        .arg(output)
        .env("PATH", "")
        .stdin(fs::File::open(stdin).unwrap())
        .output()
        .unwrap()
}

fn module(model: &str, output: &Path) -> String {
    let result = invoke(model, SETTINGS, output);
    assert!(result.status.success(), "{result:?}");
    assert!(result.stdout.is_empty() && result.stderr.is_empty());
    fs::read_to_string(output.join("cli.rs")).unwrap()
}

#[test]
fn generation_is_stable_without_a_toolchain_on_path() {
    let dir = tempdir().unwrap();
    let first = module(KINDS, dir.path());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    let mut shuffled: Value = serde_json::from_str(KINDS).unwrap();
    shuffled["shapes"]["demo#Tools"]["operations"]
        .as_array_mut()
        .unwrap()
        .reverse();
    let members = shuffled["shapes"]["demo#Numbers"]["members"]
        .as_object_mut()
        .unwrap();
    let reversed = members
        .iter()
        .rev()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    *members = reversed;
    assert_eq!(first, module(&shuffled.to_string(), dir.path()));
    assert_eq!(
        first,
        generate(&shuffled, &json!({"service": "demo#Tools"})).unwrap()
    );
}

#[test]
fn failures_leave_new_and_existing_outputs_untouched() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("generated");
    let bad = MODEL.replace("\"long\": \"tag\"", "\"long\": \"urgent\"");
    for (model, settings, context) in [
        ("{", SETTINGS, "stdin"),
        (MODEL, "{", "settings"),
        (MODEL, "{}", "service"),
        (&bad, SETTINGS, "duplicate long name --urgent"),
    ] {
        let result = invoke(model, settings, &out);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        let message = String::from_utf8(result.stderr).unwrap();
        assert!(message.contains(context), "{message}");
        assert!(!out.exists());
    }
    let first = module(MODEL, &out);
    fs::write(out.join("other.rs"), "untouched").unwrap();
    assert!(!invoke(&bad, SETTINGS, &out).status.success());
    assert_eq!(fs::read_to_string(out.join("cli.rs")).unwrap(), first);
    assert_eq!(
        fs::read_to_string(out.join("other.rs")).unwrap(),
        "untouched"
    );
}

#[cfg(unix)]
#[test]
fn refuse_to_replace_a_link() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("other");
    fs::write(&target, "untouched").unwrap();
    let link = dir.path().join("cli.rs");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert!(!invoke(MODEL, SETTINGS, dir.path()).status.success());
    assert!(link.is_symlink());
    assert_eq!(fs::read_to_string(target).unwrap(), "untouched");
    let parent = dir.path().join("redirect");
    std::os::unix::fs::symlink(dir.path(), &parent).unwrap();
    assert!(
        !invoke(MODEL, SETTINGS, &parent.join("out"))
            .status
            .success()
    );
    assert!(!dir.path().join("out").exists());
}

#[test]
fn reject_collisions_after_escaping_rust_names() {
    let mut model: Value = serde_json::from_str(KINDS).unwrap();
    model["shapes"]["demo#Tools"]["operations"]
        .as_array_mut()
        .unwrap()
        .push(json!({"target": "demo#OpSelf"}));
    model["shapes"]["demo#OpSelf"] = json!({
        "type": "operation",
        "traits": {"smithplates.cli#command": {"path": ["other"]}}
    });
    let message = generate(&model, &json!({"service": "demo#Tools"})).unwrap_err();
    assert!(
        message.contains("demo#Self") && message.contains("demo#OpSelf"),
        "{message}"
    );
}

#[test]
fn unsupported_inputs_fail_during_planning() {
    let mut model: Value = serde_json::from_str(MODEL).unwrap();
    for target in ["demo#PreviewNoteOutput", "smithy.api#Timestamp"] {
        model["shapes"]["demo#PreviewNoteInput"]["members"]["title"]["target"] = json!(target);
        let error = generate(&model, &json!({"service": "demo#Tools"})).unwrap_err();
        assert!(
            error.contains("demo#PreviewNoteInput$title") && error.contains(target),
            "{error}"
        );
    }
}

#[test]
fn sensitive_members_never_reach_the_generated_parser_or_output() {
    for (shape, name) in [
        ("demo#PreviewNoteInput", "title"),
        ("demo#PreviewNoteOutput", "headline"),
    ] {
        let mut model: Value = serde_json::from_str(MODEL).unwrap();
        model["shapes"][shape]["members"][name]["traits"]["smithy.api#sensitive"] = json!({});
        let error = generate(&model, &json!({"service": "demo#Tools"})).unwrap_err();
        assert!(
            error.contains("smithy.api#sensitive") && error.contains(name),
            "{error}"
        );
    }
}

#[test]
fn compile_and_test_fresh_output_in_the_locked_consumer() {
    let dir = tempdir().unwrap();
    let app = dir.path();
    module(MODEL, &app.join("src"));
    module(KINDS, &app.join("tests/generated"));
    for file in [
        "Cargo.toml",
        "Cargo.lock",
        "src/main.rs",
        "src/tests.rs",
        "tests/cli.rs",
    ] {
        fs::copy(Path::new("example").join(file), app.join(file)).unwrap();
    }
    fs::copy("tests/fixtures/kinds.rs", app.join("tests/kinds.rs")).unwrap();
    let result = Command::new(env!("CARGO"))
        .current_dir(app)
        .args(["test", "--locked", "--no-fail-fast"])
        .env("CARGO_TARGET_DIR", app.join("target"))
        .env("CARGO_BUILD_JOBS", "2")
        .env("CARGO_INCREMENTAL", "0")
        .env("CARGO_PROFILE_DEV_DEBUG", "0")
        .env("CARGO_PROFILE_TEST_DEBUG", "0")
        .env("RUSTUP_TOOLCHAIN", "1.101.0")
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
}
