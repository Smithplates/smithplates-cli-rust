use serde_json::json;
use std::process::Command;

fn run(args: &[&str], status: i32) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_tools"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(status), "{output:?}");
    let (stdout, stderr) = (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    );
    if status == 0 {
        assert!(stderr.is_empty(), "{stderr}");
        stdout
    } else {
        assert!(stdout.is_empty(), "{stdout}");
        stderr
    }
}

#[test]
fn preview_a_note() {
    let text = run(
        &[
            "notes",
            "preview",
            "-u",
            "  Café ",
            "--tag",
            "a",
            "-t",
            "b",
            "--detail",
            r#"{"x":5}"#,
            "--attachment",
            "AP8=",
        ],
        0,
    );
    assert!(text.ends_with('\n'));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&text).unwrap(),
        json!({"headline":"! Café","tags":["a","b"],"detail":{"x":5},"attachmentBytes":2})
    );
    assert_eq!(
        run(&["notes", "preview", "--", "-title"], 0),
        "{\"headline\":\"-title\"}\n"
    );
}

#[test]
fn preserve_document_numbers_beyond_machine_precision() {
    let detail = "[18446744073709551617123456789,0.12345678901234567890123456789]";
    let text = run(&["notes", "preview", "draft", "--detail", detail], 0);
    assert_eq!(
        text,
        format!("{{\"detail\":{detail},\"headline\":\"draft\"}}\n")
    );
}

#[test]
fn separate_help_usage_and_handler_errors() {
    let help = run(&["notes", "preview", "--help"], 0);
    for hint in [
        "Preview a note",
        "Usage:",
        "<title>",
        "--tag",
        "repeatable",
        "JSON",
        "base64",
    ] {
        assert!(help.contains(hint), "{help}");
    }
    let err = run(&["notes", "preview", "title", "--detail", "["], 2);
    assert!(err.contains("--detail"), "{err}");
    assert_eq!(
        run(&["notes", "preview", " "], 1),
        "error: title cannot be blank\n"
    );
}
