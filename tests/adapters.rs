use serde_json::{Value, json};
use smithplates_cli_rust::generate;
use std::fs::File;
use std::path::Path;
use std::process::Command;

fn fixture(kind: &str) -> (Value, Value) {
    let read = |suffix: &str| {
        let path = format!("tests/adapters/{kind}{suffix}.json");
        serde_json::from_reader(File::open(path).unwrap()).unwrap()
    };
    (read(""), read(".settings"))
}

#[test]
fn only_selected_reads_get_helpers() {
    for (kind, operation, function, excluded, error) in [
        (
            "http",
            "sample.api#DeleteItem",
            "get_item_http",
            "rusqlite",
            "GET",
        ),
        (
            "sqlite",
            "sample.store#DeleteItem",
            "find_item_sqlite",
            "reqwest",
            "sqlDeriveSelectOne",
        ),
    ] {
        let (model, mut settings) = fixture(kind);
        let source = generate(&model, &settings).unwrap();
        assert_eq!(source, generate(&model, &settings).unwrap());
        assert!(source.contains(function));
        assert!(!source.contains(excluded) && !source.contains("DeleteItem"));
        settings["derive"][0]["operation"] = json!(operation);
        let message = generate(&model, &settings).unwrap_err();
        assert!(
            message.contains(operation) && message.contains(error),
            "{message}"
        );
    }
}

#[test]
fn explicit_commands_and_derived_commands_share_the_path_check() {
    let (mut model, settings) = fixture("http");
    model["shapes"]["sample.api#DeleteItem"]["traits"]["smithplates.cli#command"] =
        json!({"path": ["items", "fetch"]});
    let message = generate(&model, &settings).unwrap_err();
    assert!(
        message.contains("items fetch")
            && message.contains("GetItem")
            && message.contains("DeleteItem"),
        "{message}"
    );
}

#[test]
fn reject_incomplete_or_unsupported_wire_bindings() {
    let (model, settings) = fixture("http");
    for (path, value, hint) in [
        (
            "/sample.api#GetItem/traits/smithy.api#http/uri",
            json!("/items/{itemId+}"),
            "label",
        ),
        (
            "/sample.api#GetItem/traits/smithy.api#http/uri",
            json!("/items"),
            "httpLabel",
        ),
        (
            "/sample.api#GetItem/traits/smithy.api#http/uri",
            json!("/items/../{itemId}"),
            "segment",
        ),
        (
            "/sample.api#GetItem/traits/smithy.api#http/uri",
            json!("/items/%2e%2e/{itemId}"),
            "segment",
        ),
        (
            "/sample.api#GetItem/traits/smithy.api#http/code",
            json!(204),
            "204",
        ),
        (
            "/sample.api#GetItemInput/members/search/traits",
            json!({}),
            "search",
        ),
        (
            "/sample.api#GetItemInput/members/search/target",
            json!("smithy.api#Document"),
            "search",
        ),
        (
            "/sample.api#GetItemOutput/members/displayName/traits",
            json!({"smithy.api#httpHeader":"Name"}),
            "httpHeader",
        ),
        (
            "/sample.api#GetItemOutput/members/inStock/target",
            json!("smithy.api#Blob"),
            "inStock",
        ),
    ] {
        let mut changed = model.clone();
        *changed["shapes"].pointer_mut(path).unwrap() = value;
        let message = generate(&changed, &settings).unwrap_err();
        assert!(
            message.contains("sample.api#GetItem") && message.contains(hint),
            "{message}"
        );
    }
}

#[test]
fn sqlite_fixture_matches_the_generated_migration() {
    let (model, _) = fixture("sqlite");
    let settings = json!({"python": {"sql": {
        "sqlite": {"enable": true, "migrationLocation": "db"},
        "outputs": [{"sourceOutputDir": "src", "testOutputDir": "tests"}]
    }}});
    let generation = smithplates::generate(&model, &settings, Path::new(".")).unwrap();
    let ddl = &generation.artifacts[Path::new("db/v1_initial_schema.sql")];
    assert_eq!(
        std::str::from_utf8(ddl).unwrap().trim_end(),
        include_str!("adapters/sqlite.sql").trim_end()
    );
}

#[test]
fn use_physical_sql_names_and_bind_in_column_index_order() {
    let (mut model, settings) = fixture("sqlite");
    let table = &mut model["shapes"]["sample.store#Item"];
    table["traits"]["smithplates.codegen.sql#sqlTable"]["name"] = json!("store \"items\"");
    let source = generate(&model, &settings).unwrap();
    assert!(source.contains(
        r#"FROM \"store \"\"items\"\"\" AS t WHERE t.\"warehouse_id\" = ? AND t.\"item_key\" = ?"#
    ));
    assert!(source.contains("::rusqlite::params![input.warehouse, input.item_id]"));
}

#[test]
fn refuse_ambiguous_or_unsupported_sql_columns() {
    let (mut model, settings) = fixture("sqlite");
    let stock = &mut model["shapes"]["sample.store#Item"]["members"]["inStock"];
    stock["traits"]["smithplates.codegen.sql#sqlColumn"]["name"] = json!("DISPLAY_NAME");
    let message = generate(&model, &settings).unwrap_err();
    assert!(message.contains("duplicate SQLite column"), "{message}");

    let (mut model, settings) = fixture("sqlite");
    model["shapes"]["sample.store#Item"]["members"]["inStock"]["target"] =
        json!("smithy.api#Document");
    let message = generate(&model, &settings).unwrap_err();
    assert!(
        message.contains("unsupported SQLite column inStock"),
        "{message}"
    );
}

#[test]
fn compile_and_run_the_generated_commands() {
    let dir = tempfile::tempdir().unwrap();
    for kind in ["http", "sqlite"] {
        let result = Command::new(env!("CARGO_BIN_EXE_smithplates-cli-rust"))
            .arg("--settings")
            .arg(format!("tests/adapters/{kind}.settings.json"))
            .arg("--output")
            .arg(dir.path().join(kind))
            .env("PATH", "")
            .stdin(File::open(format!("tests/adapters/{kind}.json")).unwrap())
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .unwrap_or_else(|| dir.path().join("target").into_os_string());
    let result = Command::new(env!("CARGO"))
        .args([
            "test",
            "--locked",
            "--test",
            "commands",
            "--manifest-path",
            "tests/adapters/Cargo.toml",
        ])
        .env("ADAPTERS_DIR", dir.path())
        .env("CARGO_TARGET_DIR", target)
        .env("CARGO_BUILD_JOBS", "2")
        .env("CARGO_PROFILE_DEV_DEBUG", "0")
        .env("CARGO_PROFILE_TEST_DEBUG", "0")
        .env("CARGO_INCREMENTAL", "0")
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
}
