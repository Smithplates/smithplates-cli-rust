#[path = "generated/cli.rs"]
pub mod cli;

use cli::{Invocation, parse};
use serde_json::json;

#[test]
fn choose_the_whole_path_and_preserve_original_names() {
    cli::command().debug_assert();
    assert_eq!(
        parse(["demo", "check"]).unwrap(),
        Invocation::OpSelf(cli::OpSelfInput {})
    );
    let args = [
        "demo",
        "data",
        "values",
        "check",
        "-128",
        "-32768",
        "--item-count",
        "-2147483648",
        "--total",
        "-9223372036854775808",
        "--ratio",
        "-1.25",
        "--rate",
        "2.5",
        "--gen",
        "abc",
        "--enabled=false",
    ];
    let Invocation::CheckNumbers(numbers) = parse(args).unwrap() else {
        panic!()
    };
    let expected = cli::CheckNumbersInput {
        type_: i8::MIN,
        sample: Some(i16::MIN),
        item_count: Some(i32::MIN),
        total: Some(i64::MIN),
        ratio: Some(-1.25_f32),
        rate: Some(2.5_f64),
        enabled: false,
        gen_: Some("abc".into()),
    };
    assert_eq!(numbers, expected);
    let json = serde_json::to_value(numbers).unwrap();
    assert_eq!(json["type"], -128);
    assert_eq!(json["gen"], "abc");
    assert_eq!(json["itemCount"], i32::MIN);
    let output: cli::CheckNumbersOutput = serde_json::from_value(json).unwrap();
    assert_eq!(output.total, Some(i64::MIN));
    let Invocation::CheckNumbers(minimal) =
        parse(["demo", "data", "values", "check", "1", "--enabled"]).unwrap()
    else {
        panic!()
    };
    assert!(minimal.enabled);
    assert!(minimal.sample.is_none());
}

#[test]
fn validate_all_scalars_and_list_elements() {
    for values in [
        vec!["check", "0"],
        vec!["check", "128", "--enabled"],
        vec!["check", "0", "32768", "--enabled"],
        vec!["check", "0", "--enabled", "--item-count", "2147483648"],
        vec!["check", "0", "--enabled", "--total", "9223372036854775808"],
        vec!["check", "0", "--enabled", "--ratio", "1e100"],
        vec!["check", "0", "--enabled", "--rate", "NaN"],
        vec!["upload", "1"],
        vec!["upload", "--blobs", "YQ=="],
        vec!["upload", "1", "x", "--blobs", "YQ=="],
        vec!["upload", "1", "--blobs", "YQ==", "--blobs", "A"],
        vec![
            "upload", "1", "--blobs", "YQ==", "--docs", "true", "--docs", "[}",
        ],
    ] {
        let args = ["demo", "data", "values"]
            .into_iter()
            .chain(values.iter().copied());
        assert!(parse(args).is_err(), "{values:?}");
    }
}

#[test]
fn accept_repeated_positionals_and_flags_in_order() {
    let args = [
        "demo", "data", "values", "upload", "-1", "2", "--blobs", "YQ==", "--docs", "null",
        "--blobs", "AAE=", "--docs", "[3]", "--flags", "false", "--flags", "true",
    ];
    assert_eq!(
        parse(args).unwrap(),
        Invocation::Upload(cli::UploadInput {
            ids: vec![-1, 2],
            blobs: vec![vec![97], vec![0, 1]],
            docs: Some(vec![json!(null), json!([3])]),
            flags: Some(vec![false, true]),
        })
    );
}
