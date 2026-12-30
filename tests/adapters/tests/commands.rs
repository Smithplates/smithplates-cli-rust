use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

fn run(cmd: &mut Command, code: i32) -> String {
    let output = cmd.output().unwrap();
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    if code == 0 {
        assert!(output.stderr.is_empty(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    } else {
        assert!(output.stdout.is_empty(), "{output:?}");
        String::from_utf8(output.stderr).unwrap()
    }
}

#[test]
fn help_needs_no_configuration() {
    for (bin, var, path) in [
        (
            env!("CARGO_BIN_EXE_catalog"),
            "CATALOG_URL",
            ["items", "fetch"],
        ),
        (
            env!("CARGO_BIN_EXE_inventory"),
            "INVENTORY_DB",
            ["sqlite", "find-item"],
        ),
    ] {
        for args in [&[][..], &path[..]] {
            let help = run(
                Command::new(bin).env_remove(var).args(args).arg("--help"),
                0,
            );
            assert!(help.contains("Usage:") && help.contains(path[0]), "{help}");
        }
    }
}

fn catalog(url: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_catalog"));
    cmd.env("CATALOG_URL", url)
        .args(["items", "fetch", "--item-id"]);
    cmd
}

fn serve(status: &str, body: &str) -> (String, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1/", listener.local_addr().unwrap());
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut lines = BufReader::new(&stream).lines();
        let request = lines.next().unwrap().unwrap();
        for line in lines {
            if line.unwrap().is_empty() {
                break;
            }
        }
        stream.write_all(response.as_bytes()).unwrap();
        sender.send(request).unwrap();
    });
    (url, receiver)
}

fn fetch(args: &[&str], status: &str, body: &str, exit: i32) -> (String, String) {
    let (url, receiver) = serve(status, body);
    let output = run(catalog(&url).args(args), exit);
    (
        receiver.recv_timeout(Duration::from_secs(5)).unwrap(),
        output,
    )
}

#[test]
fn get_encodes_one_segment_and_the_named_query() {
    let value = "aZ09-._~ /?#%:;@&=+$,!*'()[]\\é\t\n";
    let encoded =
        "aZ09-._~%20%2F%3F%23%25%3A%3B%40%26%3D%2B%24%2C%21%2A%27%28%29%5B%5D%5C%C3%A9%09%0A";
    let (request, output) = fetch(
        &[value, "--search", value],
        "200 OK",
        r#"{"displayName":"Café","inStock":false}"#,
        0,
    );
    assert_eq!(
        request,
        format!("GET /v1/items/{encoded}?search-term={encoded} HTTP/1.1")
    );
    assert_eq!(
        serde_json::from_str::<Value>(&output).unwrap(),
        json!({"displayName": "Café", "inStock": false})
    );
    let (request, _) = fetch(
        &["../%2e%2e\\x", "--search", "%20"],
        "200 OK",
        r#"{"displayName":"Book"}"#,
        0,
    );
    assert_eq!(
        request,
        "GET /v1/items/..%2F%252e%252e%5Cx?search-term=%2520 HTTP/1.1"
    );
}

#[test]
fn shared_shape_decodes_responses_by_member_name() {
    let (url, request) = serve("200 OK", r#"{"key":"server","revision":8}"#);
    let output = run(
        Command::new(env!("CARGO_BIN_EXE_catalog"))
            .env("CATALOG_URL", format!("{url}base%20path"))
            .args(["http", "echo", "--key", "a:b", "--revision", "7"]),
        0,
    );
    assert_eq!(
        request.recv_timeout(Duration::from_secs(5)).unwrap(),
        "GET /v1/base%20path/echo/a%3Ab?echo%3Arevision=7 HTTP/1.1"
    );
    assert_eq!(
        serde_json::from_str::<Value>(&output).unwrap(),
        json!({"key": "server", "revision": 8})
    );
}

#[test]
fn get_preserves_document_presence_and_large_numbers() {
    let get = |body| {
        let (_, output) = fetch(&["42"], "200 OK", body, 0);
        serde_json::from_str::<Value>(&output).unwrap()
    };
    assert_eq!(get(r#"{"displayName":"Book"}"#).get("details"), None);
    assert_eq!(
        get(r#"{"displayName":"Book","details":null}"#).get("details"),
        Some(&Value::Null)
    );
    let output = get(
        r#"{"displayName":"Book","details":[184467440737095516161234,0.1234567890123456789012345]}"#,
    );
    assert_eq!(
        output["details"].to_string(),
        "[184467440737095516161234,0.1234567890123456789012345]"
    );
}

#[test]
fn http_helper_rejects_float_overflow_in_scalars_and_lists() {
    let (_, output) = fetch(
        &["42"],
        "200 OK",
        r#"{"displayName":"Book","price":1.25,"samples":[-0.5]}"#,
        0,
    );
    assert_eq!(
        serde_json::from_str::<Value>(&output).unwrap(),
        json!({"displayName":"Book","price":1.25,"samples":[-0.5]})
    );
    for (field, body) in [
        ("price", r#"{"displayName":"Book","price":1e100}"#),
        ("samples", r#"{"displayName":"Book","samples":[1,-1e100]}"#),
    ] {
        let (_, error) = fetch(&["42"], "200 OK", body, 1);
        assert!(
            error.contains(&format!("non-finite HTTP JSON value in {field}")),
            "{error}"
        );
    }
}

#[test]
fn get_checks_status_then_decodes_the_output() {
    let (request, error) = fetch(&["42"], "404 Not Found", "private detail", 1);
    assert_eq!(request, "GET /v1/items/42 HTTP/1.1");
    assert!(
        error.contains("404") && !error.contains("private detail"),
        "{error}"
    );
    let (_, error) = fetch(
        &["42"],
        "201 Created",
        r#"{"displayName":"wrong status"}"#,
        1,
    );
    assert!(error.contains("201"), "{error}");
    for body in [
        "[",
        r#"["positional", true]"#,
        r#"{"displayName":42}"#,
        "{}",
    ] {
        let (_, error) = fetch(&["42"], "200 OK", body, 1);
        assert!(error.contains("JSON"), "{error}");
    }
}

#[test]
fn reject_ambiguous_paths_and_invalid_base_urls_before_sending() {
    for label in ["", ".", ".."] {
        let error = run(catalog("http://127.0.0.1:1").arg(label), 1);
        assert!(error.contains("path label"), "{error}");
    }
    let error = run(
        catalog("http://127.0.0.1:1/path?existing=query").arg("ok"),
        1,
    );
    assert!(
        error.contains("base URL") && !error.contains("existing"),
        "{error}"
    );
}

fn lookup(path: &Path, item: &str, warehouse: &str, code: i32) -> String {
    run(
        Command::new(env!("CARGO_BIN_EXE_inventory"))
            .env("INVENTORY_DB", path)
            .args([
                "sqlite",
                "find-item",
                "--item-id",
                item,
                "--warehouse",
                warehouse,
            ]),
        code,
    )
}

#[test]
fn select_one_binds_both_keys_and_decodes_generated_text_booleans() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inventory.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(include_str!("../sqlite.sql")).unwrap();
    let item = "O'Brien ?; --";
    for (key, warehouse, name, stock, listed) in [
        (item, 3, "Book", Some(true), false),
        (item, 5, "Other branch", None, true),
        ("different", 3, "Other item", Some(false), true),
    ] {
        db.execute(
            "INSERT INTO catalog_items (item_key, warehouse_id, display_name, in_stock, is_listed)
             VALUES (?, ?, ?, ?, ?)",
            params![key, warehouse, name, stock, listed],
        )
        .unwrap();
    }
    let find = |warehouse, code| lookup(&path, item, warehouse, code);
    assert_eq!(
        serde_json::from_str::<Value>(&find("3", 0)).unwrap(),
        json!({"itemId": item, "warehouse": 3, "displayName": "Book", "inStock": true, "listed": false})
    );
    assert_eq!(
        serde_json::from_str::<Value>(&find("5", 0)).unwrap(),
        json!({"itemId": item, "warehouse": 5, "displayName": "Other branch", "listed": true})
    );
    assert!(find("7", 1).contains("SQLite query failed"));
    assert!(find("invalid", 2).contains("--warehouse"));
    for value in ["true", "01", " 1", "2"] {
        db.execute("UPDATE catalog_items SET in_stock = ?", [value])
            .unwrap();
        assert!(find("3", 1).contains("expected SQLite boolean 0 or 1"));
    }
    db.execute_batch("UPDATE catalog_items SET in_stock = NULL, display_name = x'FF'")
        .unwrap();
    assert!(find("3", 1).contains("SQLite query failed"));
}

#[test]
fn select_one_accepts_only_zero_and_one_as_integer_booleans() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inventory.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(
        "CREATE TABLE catalog_items (
            item_key TEXT, warehouse_id INTEGER, display_name TEXT, in_stock INTEGER, is_listed INTEGER
        );
        INSERT INTO catalog_items VALUES ('A', 1, 'Book', 0, 1);",
    )
    .unwrap();
    let find = |code| lookup(&path, "A", "1", code);
    assert_eq!(
        serde_json::from_str::<Value>(&find(0)).unwrap(),
        json!({"itemId":"A", "warehouse":1, "displayName":"Book", "inStock":false, "listed":true})
    );
    for update in [
        "UPDATE catalog_items SET is_listed = 2",
        "UPDATE catalog_items SET is_listed = -1",
        "UPDATE catalog_items SET is_listed = 1.5",
        "UPDATE catalog_items SET is_listed = x'31'",
        "UPDATE catalog_items SET is_listed = NULL",
    ] {
        db.execute_batch(update).unwrap();
        assert!(
            find(1).contains("expected SQLite boolean 0 or 1"),
            "{update}"
        );
    }
}
