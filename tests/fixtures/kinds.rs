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
fn boolean_options_take_values_and_flags_preserve_presence() {
    let configure = |args: &[&str]| {
        let command = ["demo", "configure"];
        parse(command.into_iter().chain(args.iter().copied()))
    };
    assert_eq!(
        configure(&["--enabled", "false", "-f"]).unwrap(),
        Invocation::Configure(cli::ConfigureInput {
            enabled: false,
            force: true,
            visible: None,
            verbose: None,
        })
    );
    assert_eq!(
        configure(&[
            "-e",
            "true",
            "--force=false",
            "--visible=false",
            "--verbose",
        ])
        .unwrap(),
        Invocation::Configure(cli::ConfigureInput {
            enabled: true,
            force: false,
            visible: Some(false),
            verbose: Some(true),
        })
    );
    for args in [
        &["--force"][..],
        &["--enabled", "true"],
        &["--force", "--enabled"],
        &["--force", "--enabled", "true", "--visible"],
        &["--force", "--enabled", "yes"],
    ] {
        assert!(configure(args).is_err(), "{args:?}");
    }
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
fn accept_repeated_positionals_and_options_in_order() {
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

struct Readings(cli::OpSelfOutput);

impl cli::Handler for Readings {
    fn self_(&mut self, _: cli::OpSelfInput) -> Result<cli::OpSelfOutput, String> {
        Ok(self.0.clone())
    }

    fn check_numbers(
        &mut self,
        _: cli::CheckNumbersInput,
    ) -> Result<cli::CheckNumbersOutput, String> {
        unreachable!()
    }

    fn configure(&mut self, _: cli::ConfigureInput) -> Result<cli::ConfigureOutput, String> {
        unreachable!()
    }

    fn upload(&mut self, _: cli::UploadInput) -> Result<cli::UploadOutput, String> {
        unreachable!()
    }
}

#[test]
fn validate_floating_point_output_before_serialization() {
    let args = ["demo", "check"];
    let valid = cli::OpSelfOutput {
        peak: f32::MAX,
        average: None,
        samples: vec![-0.25],
        sample_rates: None,
    };
    let mut handler = Readings(valid.clone());
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    assert_eq!(cli::run(args, &mut handler, &mut stdout, &mut stderr), 0);
    assert!(stderr.is_empty());
    let decoded: cli::OpSelfOutput = serde_json::from_slice(&stdout).unwrap();
    assert_eq!(decoded, valid);

    for (member, invalid) in [
        (
            "peak",
            cli::OpSelfOutput {
                peak: valid.peak * 2.0,
                ..valid.clone()
            },
        ),
        (
            "average",
            cli::OpSelfOutput {
                average: Some(f64::NAN),
                ..valid.clone()
            },
        ),
        (
            "samples",
            cli::OpSelfOutput {
                samples: vec![0.0, f32::NEG_INFINITY],
                ..valid.clone()
            },
        ),
        (
            "sampleRates",
            cli::OpSelfOutput {
                sample_rates: Some(vec![1.0, f64::INFINITY]),
                ..valid
            },
        ),
    ] {
        let mut handler = Readings(invalid);
        let error = parse(args).unwrap().dispatch(&mut handler).unwrap_err();
        assert!(
            error.contains("non-finite") && error.contains(member),
            "{error}"
        );
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        assert_eq!(cli::run(args, &mut handler, &mut stdout, &mut stderr), 1);
        assert!(stdout.is_empty(), "{stdout:?}");
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            format!("error: {error}\n")
        );
    }
}
