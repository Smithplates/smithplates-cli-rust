use super::cli::{self, Handler, Invocation, Output, PreviewNoteInput, PreviewNoteOutput};
use serde_json::json;

#[derive(Default)]
struct Recorder(Vec<PreviewNoteInput>);

impl Handler for Recorder {
    fn preview_note(&mut self, input: PreviewNoteInput) -> Result<PreviewNoteOutput, String> {
        self.0.push(input);
        Ok(PreviewNoteOutput {
            headline: "recorded".into(),
            tags: None,
            detail: None,
            attachment_bytes: None,
        })
    }
}

#[test]
fn inject_a_handler_and_inspect_typed_data() {
    let invocation = cli::parse([
        "app",
        "notes",
        "preview",
        "--urgent=false",
        "draft",
        "-t",
        "a",
        "--tag",
        "b",
        "--attachment",
        "AP8=",
        "--detail",
        r#"{"id":[1,true]}"#,
    ])
    .unwrap();
    let mut recorder = Recorder::default();
    let Output::PreviewNote(result) = invocation.dispatch(&mut recorder).unwrap();
    assert_eq!(result.headline, "recorded");
    assert_eq!(
        recorder.0,
        [PreviewNoteInput {
            title: "draft".into(),
            urgent: Some(false),
            tags: Some(vec!["a".into(), "b".into()]),
            attachment: Some(vec![0, 255]),
            detail: Some(json!({"id": [1, true]})),
        }]
    );

    let Invocation::PreviewNote(input) = cli::parse(["app", "notes", "preview", "draft"]).unwrap();
    assert_eq!(
        serde_json::to_value(input).unwrap(),
        json!({"title":"draft"})
    );
}

#[test]
fn optional_documents_distinguish_missing_from_json_null() {
    for (args, expected) in [
        (vec![], None),
        (vec!["--detail", "null"], Some(json!(null))),
        (
            vec!["--detail", r#"{"id":null}"#],
            Some(json!({"id": null})),
        ),
    ] {
        let argv = ["app", "notes", "preview", "draft"].into_iter().chain(args);
        let Invocation::PreviewNote(input) = cli::parse(argv).unwrap();
        assert_eq!(input.detail, expected);
        let json = serde_json::to_string(&input).unwrap();
        let decoded: PreviewNoteInput = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, input);

        let output = super::Preview.preview_note(input).unwrap();
        let json = serde_json::to_value(&output).unwrap();
        assert_eq!(json.get("detail"), expected.as_ref());
        let decoded: PreviewNoteOutput = serde_json::from_value(json).unwrap();
        assert_eq!(decoded, output);
    }
}

#[test]
fn help_and_parse_errors_never_call_the_handler() {
    let mut recorder = Recorder::default();
    for (args, expected) in [
        (vec!["--help"], 0),
        (vec!["notes", "--help"], 0),
        (vec!["notes", "preview", "-h"], 0),
        (vec![], 2),
        (vec!["notes"], 2),
        (vec!["notes", "unknown"], 2),
        (vec!["notes", "preview"], 2),
        (vec!["notes", "preview", "x", "--tag"], 2),
        (vec!["notes", "preview", "x", "--unknown"], 2),
        (vec!["notes", "preview", "x", "--urgent=wrong"], 2),
        (vec!["notes", "preview", "x", "--urgent", "-u"], 2),
        (vec!["notes", "preview", "x", "--attachment", "??"], 2),
        (vec!["notes", "preview", "x", "--detail", "{"], 2),
    ] {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let argv = std::iter::once("app").chain(args.iter().copied());
        let status = cli::run(argv, &mut recorder, &mut out, &mut err);
        assert_eq!(status, expected, "{args:?}");
        assert_eq!(out.is_empty(), status != 0, "{args:?}");
        assert_eq!(err.is_empty(), status == 0, "{args:?}");
        assert!(recorder.0.is_empty(), "{args:?}");
    }
}

#[test]
fn report_output_failure_without_retrying_the_handler() {
    let mut recorder = Recorder::default();
    let mut errors = Vec::new();
    let status = cli::run(
        ["app", "notes", "preview", "draft"],
        &mut recorder,
        &mut [0_u8; 0][..],
        &mut errors,
    );
    assert_eq!(status, 1);
    assert_eq!(recorder.0.len(), 1);
    assert!(String::from_utf8(errors).unwrap().contains("stdout:"));
}
