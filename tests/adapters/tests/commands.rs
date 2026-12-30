use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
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

fn catalog(url: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_catalog"));
    cmd.env("CATALOG_URL", url)
        .args(["items", "fetch", "--item-id"]);
    cmd
}

fn fetch(args: &[&str], status: &str, body: &str, exit: i32) -> (String, String) {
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
    let output = run(catalog(&url).args(args), exit);
    (
        receiver.recv_timeout(Duration::from_secs(5)).unwrap(),
        output,
    )
}

#[test]
fn get_encodes_one_segment_and_the_named_query() {
    let (request, output) = fetch(
        &["a/b ?#%", "--search", "a & b=1+"],
        "200 OK",
        r#"{"displayName":"Café","inStock":false}"#,
        0,
    );
    assert_eq!(
        request,
        "GET /v1/items/a%2Fb%20%3F%23%25?search-term=a+%26+b%3D1%2B HTTP/1.1"
    );
    assert_eq!(
        serde_json::from_str::<Value>(&output).unwrap(),
        json!({"displayName": "Café", "inStock": false})
    );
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
    for label in ["", ".", "..", "line\nbreak"] {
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

#[test]
fn select_one_binds_both_keys_and_decodes_nullable_columns() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("inventory.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(
        "CREATE TABLE catalog_items (
            item_key TEXT, warehouse_id INTEGER, display_name TEXT, in_stock INTEGER,
            PRIMARY KEY (warehouse_id, item_key)
        );",
    )
    .unwrap();
    let item = "O'Brien ?; --";
    for (key, warehouse, name, stock) in [
        (item, 3, "Book", Some(true)),
        (item, 5, "Other branch", None),
        ("different", 3, "Other item", Some(false)),
    ] {
        db.execute(
            "INSERT INTO catalog_items VALUES (?, ?, ?, ?)",
            params![key, warehouse, name, stock],
        )
        .unwrap();
    }
    let lookup = |warehouse: &str, code| {
        run(
            Command::new(env!("CARGO_BIN_EXE_inventory"))
                .env("INVENTORY_DB", &path)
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
    };
    assert_eq!(
        serde_json::from_str::<Value>(&lookup("3", 0)).unwrap(),
        json!({"itemId": item, "warehouse": 3, "displayName": "Book", "inStock": true})
    );
    assert_eq!(
        serde_json::from_str::<Value>(&lookup("5", 0)).unwrap(),
        json!({"itemId": item, "warehouse": 5, "displayName": "Other branch"})
    );
    assert!(lookup("7", 1).contains("SQLite query failed"));
    assert!(lookup("invalid", 2).contains("--warehouse"));
    db.execute_batch("UPDATE catalog_items SET display_name = NULL")
        .unwrap();
    assert!(lookup("3", 1).contains("SQLite query failed"));
}
