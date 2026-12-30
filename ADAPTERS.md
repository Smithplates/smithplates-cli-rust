# Derive commands from HTTP and SQLite operations

Select reads by absolute operation ID in the provider's `derive` array. Each
operation must belong to `service`. The default path is the kind followed by
the operation name in kebab case. Use `path` to replace both. For example,
these settings expose `catalog items fetch --item-id A1 --search blue`:

```json
{
  "service": "sample.api#Catalog",
  "derive": [
    {"operation": "sample.api#GetItem", "kind": "http", "path": ["items", "fetch"]},
    {"operation": "sample.api#Echo", "kind": "http"}
  ]
}
```

Explicit `@command` operations remain available. The planner rejects repeated
selections and selecting an explicit command again. Commands can share groups,
but a full path cannot duplicate another path or be its prefix. Selecting an
unsupported operation fails generation. Both examples leave `DeleteItem` out.

## Run the examples

From the repository root, run `cargo test --locked --test adapters`. This
generates both modules, builds two applications with the [consumer lockfile](tests/adapters/Cargo.lock)
and runs them against a loopback server and a temporary SQLite file. The
consumer uses bundled SQLite, which needs a C compiler.

| Example | Smithy | Settings | Injected handler |
| --- | --- | --- | --- |
| `catalog items fetch --item-id A1` | [HTTP](tests/adapters/http.smithy) | [Custom path](tests/adapters/http.settings.json) | [catalog.rs](tests/adapters/src/bin/catalog.rs) |
| `catalog http echo --key A1 --revision 7` | [Shared input and output](tests/adapters/http.smithy) | [Default path](tests/adapters/http.settings.json) | [catalog.rs](tests/adapters/src/bin/catalog.rs) |
| `inventory sqlite find-item --warehouse 3 --item-id A1` | [SQLite](tests/adapters/sqlite.smithy) | [Default path](tests/adapters/sqlite.settings.json) | [inventory.rs](tests/adapters/src/bin/inventory.rs) |

To build the examples for your own endpoint or database:

```sh
cargo build --locked
export ADAPTERS_DIR="$PWD/target/adapters"
for kind in http sqlite; do
  target/debug/smithplates-cli-rust \
    --settings "tests/adapters/$kind.settings.json" \
    --output "$ADAPTERS_DIR/$kind" < "tests/adapters/$kind.json"
done
cargo build --locked --manifest-path tests/adapters/Cargo.toml \
  --target-dir "$ADAPTERS_DIR/build"
```

The examples read environment variables and open clients or connections
inside the handlers. Help works without configuration:

```sh
"$ADAPTERS_DIR/build/debug/catalog" items fetch --help
"$ADAPTERS_DIR/build/debug/inventory" sqlite find-item --help
```

The JSON fixtures are Smithy 2.0 projections. To assemble the IDL yourself,
use `smithy ast --no-config tests/adapters/http.smithy`. The provider's
[registry prerequisites](README.md#provider-settings-and-adapters) apply to
both adapters. For the SQLite projection, set `SMITHPLATES_MODELS` to the
directory of Smithplates IDLs:

```sh
smithy ast --no-config tests/adapters/sqlite.smithy \
  "$SMITHPLATES_MODELS/smithplates.codegen.sql.smithy" \
  "$SMITHPLATES_MODELS/smithplates.codegen.sql.service.smithy"
```

The checked SQLite fixture omits imported trait definitions and the
`DerivedStruct` documentation. The full projection works on stdin too.

## HTTP GET

The application supplies the blocking client, base URL, credentials, timeout
and redirect policy. For example, with a server returning
`{"displayName":"Book","inStock":true}` at `GET /v1/items/A1?search-term=blue`:

```sh
CATALOG_URL=http://127.0.0.1:8080/v1 \
  "$ADAPTERS_DIR/build/debug/catalog" items fetch --item-id A1 --search blue
```

`cli::run_env` parses the arguments and dispatches the selected operation.
The [catalog handler](tests/adapters/src/bin/catalog.rs) calls `connect()`
to read `CATALOG_URL` and build a client with a five-second timeout:

```rust
impl cli::Handler for Catalog {
    fn get_item(&mut self, input: cli::GetItemInput) -> Result<cli::GetItemOutput, String> {
        let (client, url) = connect()?;
        cli::get_item_http(&client, &url, input)
    }

    fn echo(&mut self, input: cli::EchoInput) -> Result<cli::EchoOutput, String> {
        let (client, url) = connect()?;
        cli::echo_http(&client, &url, input)
    }
}
```

- Use `reqwest` 0.13 with `blocking`. The [example manifest](tests/adapters/Cargo.toml)
  disables default features for loopback HTTP. Enable a TLS backend for HTTPS.
- The base URL may include a path prefix. Credentials, queries and fragments
  in the base URL are rejected. Give the client any required auth headers.
- Use `/` or a path of literal segments (ASCII letters, digits, `-._~`) and
  whole-segment `{labels}`. Each `@httpLabel` must be required and used once.
  Empty labels, `.` and `..` are rejected. Use `@httpQuery` for named
  parameters; absent optional values are omitted. Inputs support String,
  Boolean, Byte, Short, Integer and Long.
- Pass raw values. Labels, query names and query values preserve only ASCII
  letters, digits and `-._~`. All other UTF-8 bytes are percent-encoded once:
  `a/b c:;` becomes `a%2Fb%20c%3A%3B`, and a literal `%` becomes `%25`.
- The response must match `@http(code:)` (default 200). A nonempty output
  expects a JSON object with the original member names and the planner's
  supported JSON types except blobs. Unit and empty outputs ignore the body.
  Status and decoding failures return errors without the response body.
- `@httpLabel` and `@httpQuery` apply only to the request. `Echo` shares one
  shape in both directions: `GET /echo/A1?echo%3Arevision=7` expects a JSON
  response such as `{"key":"A1","revision":7}`.
- Enable `serde_json/arbitrary_precision` to preserve large integers and long
  decimals in `Document` values. An absent optional document stays absent;
  explicit `null` stays `null`. The HTTP helper rejects non-finite `Float`
  and `Double` results, including list elements, before returning.
- Greedy labels, URI queries, request bodies, header bindings, `@jsonName`,
  WebSockets and custom HTTP serialization are unsupported.

## SQLite primary-key lookup

The inventory handler opens an existing database read-only and calls
`cli::find_item_sqlite(&db, input)`. Try it with `sqlite3` and the
[schema](tests/adapters/sqlite.sql) checked against the Smithplates migration:

```sh
db=$(mktemp)
sqlite3 "$db" < tests/adapters/sqlite.sql
sqlite3 "$db" "INSERT INTO catalog_items
  (item_key, warehouse_id, display_name, in_stock, is_listed)
  VALUES ('A1', 3, 'Book', 1, 0);"
INVENTORY_DB="$db" "$ADAPTERS_DIR/build/debug/inventory" \
  sqlite find-item --warehouse 3 --item-id A1
rm "$db"
```

- Use `rusqlite` 0.44. Select `@sqlDeriveSelectOne` with `DerivedStruct`
  input, no joins and the target `@sqlTable` as output. Every primary key
  becomes a required input, including keys generated on insert.
- Smithplates validates the projected schema and annotated queries. The
  adapter quotes physical table and column names and binds `?` parameters
  in SQL order, including `@sqlColumnIndex` overrides. CLI values never
  enter the SQL string.
- Use String, Boolean, Integer, Long or Blob columns with matching SQLite
  storage. Blob keys require `base64` 0.23 in the consumer. The query must
  yield exactly one decodable row. Optional `NULL` values are omitted from
  the JSON output.
- Smithplates generates `TEXT` columns for Boolean. The adapter accepts
  exactly `'0'` and `'1'` as text or `0` and `1` as integers. `NULL` is
  valid only for optional columns. Other values fail decoding.
- Writes, general selects, joins and JSON columns are unsupported.
