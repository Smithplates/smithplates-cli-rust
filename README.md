# smithplates-cli-rust

Generate one `cli.rs` module from a projected Smithy 2.0 JSON model. The
module builds a clap parser and calls a typed `Handler` supplied by the
application. The generator runs without Cargo, rustc, rustfmt or a search
path. Building a consumer is a separate step.

## Run the example

Run these commands from the repository root with Rust 1.101.0. With a
prebuilt provider, use its path in place of `target/debug/smithplates-cli-rust`
and skip the first command.

```sh
cargo build --locked --bin smithplates-cli-rust
target/debug/smithplates-cli-rust --settings example/settings.json \
  --output example/src < example/model.json
cargo run --quiet --locked --manifest-path example/Cargo.toml -- notes preview --help
cargo run --quiet --locked --manifest-path example/Cargo.toml -- \
  notes preview Lunch -u -t work --tag café --detail '{"seats":2}' --attachment AP8=
```

```json
{"attachmentBytes":2,"detail":{"seats":2},"headline":"! Lunch","tags":["work","café"]}
```

The [example model](example/notes.smithy) declares `@command(path: ["notes", "preview"])`.
[Settings](example/settings.json) select `{"service":"demo#Tools"}`.
The provider validates the selection and generated names before creating the
output directory. It replaces only `cli.rs` via a temporary file in that
directory. Keep application code in separate files.

The checked-in [projection](example/model.json) includes the `demo` shapes.
To regenerate from IDL with `rusty-smithy` and a sibling checkout of
[smithplates-cli](https://github.com/Smithplates/smithplates-cli), run:

```sh
rusty-smithy build --offline -c example/smithy-build.json \
  --output target/model ../smithplates-cli/models/smithplates.cli.smithy
target/debug/smithplates-cli-rust --settings example/settings.json \
  --output target/regenerated < target/model/source/model/model.json
cmp example/src/cli.rs target/regenerated/cli.rs
```

## Embed the module

Generate into your crate's `src` directory. Use the [consumer manifest](example/Cargo.toml)
and commit your lockfile. The parser needs clap 4.6, serde 1 with `derive`,
serde_json 1 and, for blob inputs, base64 0.23. Enable `serde_json/arbitrary_precision`
in the consumer to preserve large integers and long decimals in `Document` values:

```toml
serde_json = { version = "1", features = ["arbitrary_precision"] }
```

```rust
pub mod cli;

struct App;

impl cli::Handler for App {
    fn preview_note(
        &mut self,
        input: cli::PreviewNoteInput,
    ) -> Result<cli::PreviewNoteOutput, String> {
        Ok(cli::PreviewNoteOutput {
            headline: input.title,
            detail: input.detail,
            tags: input.tags,
            attachment_bytes: input.attachment.map(|bytes| bytes.len() as i64),
        })
    }
}

fn main() -> std::process::ExitCode {
    cli::run_env(&mut App)
}
```

- `command()` builds a `clap::Command`. Help uses Smithy operation
  documentation when available.
- `parse(argv)` takes the program name followed by command words and
  arguments. It returns `Result<Invocation, clap::Error>` without exiting.
  `invocation.dispatch(&mut handler)` returns `Result<Output, String>`.
- `run(argv, &mut handler, &mut stdout, &mut stderr)` writes to the supplied
  streams and returns a `u8`. `run_env` uses the process arguments and streams.
  See the [recording handler](example/src/tests.rs) and [process tests](example/tests/cli.rs).

| Result | Status | stdout | stderr |
| --- | ---: | --- | --- |
| Success | 0 | One JSON object and a newline | Empty |
| Help | 0 | clap help | Empty |
| Usage or value error | 2 | Empty | clap diagnostic |
| Handler error | 1 | Empty | `error: ` followed by the handler message |
| Output error | 1 | May be partial | Error diagnostic |

Help and usage errors skip dispatch. A failed write never retries the handler.
`dispatch` rejects NaN and infinities in floating-point outputs, including
list elements. `run` reports these errors on stderr and returns 1 with empty
stdout. Return public error messages from handlers; the CLI prints them verbatim.
The planner rejects `@sensitive` input and output members. Generated `Debug`
implementations include field values. Keep sensitive data out of command
arguments and diagnostic logs.

## Types and arguments

The planner selects explicit `@command` operations on the service and its
resources. Choose one binding per input member:

| Annotation | Behavior |
| --- | --- |
| `@arg(position: 1)` | Positional argument. `position` is required and starts at 1. |
| `@option(long: "tag", short: "t")` | Named argument. Each occurrence takes a value, e.g. `--tag work` or `-t work`. |
| `@flag(long: "urgent", short: "u")` | Scalar Boolean or Boolean alias only. `--urgent` and `-u` set true; `--urgent=false` sets false. |

For `@option` and `@flag`, `long` defaults to the kebab-case member name
and `short` is optional. Without an annotation, scalar Booleans become flags
and all other inputs become options, including lists of Booleans.
An input marked `@required` must appear. An explicit `false` satisfies it.

**Migration:** Keep `@arg(position: ...)` for positional arguments. Replace
named `@arg` annotations with `@option` for values or `@flag` for Boolean
switches. Import the new traits from `smithplates.cli`. Only `@arg` and
`@option` accept `encoding`. See the [updated notes model](example/notes.smithy).

| Smithy | Rust | CLI value |
| --- | --- | --- |
| String | `String` | UTF-8 text |
| Boolean | `bool` | Positional arguments, options and list elements take `true` or `false`, e.g. `--enabled false`. Flags use `=` for explicit values. |
| Byte, Short, Integer, Long | `i8`, `i16`, `i32`, `i64` | Signed decimal integer in range |
| Float, Double | `f32`, `f64` | Finite number |
| Document | `serde_json::Value` | One JSON value |
| Blob | `Vec<u8>` | Standard base64 with required padding |
| List | `Vec<T>` | Repeat an option once per element, or supply successive final positional values |

Required fields use `T`. Optional fields use `Option<T>`, including flags
and lists. An absent flag is `None`. Struct fields are snake case, with a
trailing underscore for Rust keywords. Serde preserves Smithy names, omits
`None` and encodes output blobs as byte arrays. Unit outputs produce `{}`.
For an optional `Document`, a missing member deserializes as `None` and an
explicit JSON `null` as `Some(serde_json::Value::Null)`.
The planner rejects nested lists, unsupported shapes and ambiguous bindings.

## Provider settings and adapters

For a Smithplates build, select the provider explicitly. The host supplies
the projected JSON on stdin and passes only the inner `settings` object:

```json
{
  "providers": {
    "smithplates-cli-rust": {
      "output": "cli",
      "settings": {"service": "demo#Tools"}
    }
  }
}
```

The resulting file is `cli/cli.rs`. For `Smithplates/smithplates-cli-rust:v0.1.0`,
declare both `Smithplates/Smithplates:rust-v0.1.0` and
`Smithplates/smithplates-cli:v0.1.0` alongside the provider, even without SQL.
Library callers can use `smithplates_cli_rust::generate(&model, &settings)`
to obtain the same source in memory.

`derive` explicitly selects operations for generated HTTP GET or SQLite
select-one helpers. The application supplies a blocking reqwest client and
base URL, or a rusqlite connection. No operation is derived implicitly.
See [HTTP and SQLite adapters](ADAPTERS.md) for supported bindings,
dependencies and runnable examples.

## Verify

```sh
cargo test --locked
```

Tests compare regeneration after reordering the model, check failure before
publication, and compile fresh modules in disposable, locked consumer crates.
For offline testing, fetch the locked dependencies of the root, `example`
and `tests/adapters` crates first, then set `CARGO_NET_OFFLINE=true`.

## Registry release

On PRs and manual runs, [Release](.github/workflows/release.yml) checks
`rusty-smithy.json` against the Cargo version, exact prerequisites and SHA-256
of the locked `x86_64-unknown-linux-gnu` build. The staged executable generates
`cli.rs` from the example in an empty directory outside the checkout.
Before tagging the provider, confirm both [prerequisite tags](#provider-settings-and-adapters)
are selectable (`active` or `deprecated`) on the registry's `main` branch.

1. Keep `SMITHPLATES_RELEASES_ENABLED` unset until registry activation,
   immutable releases and protected `v*` tags are in place. Restrict both
   environments to those tags and require independent approval. Store
   `REGISTRY_ISSUE_TOKEN` only in `registry-request`, scoped to Issues write
   access on the registry alone.
2. With rollout approval, set the repository variable to `true`. Before tagging,
   verify the reviewed commit is in the first-parent history of `main`
   (`git fetch origin main` then `git log --first-parent FETCH_HEAD`).
   Create a protected `vX.Y.Z` tag matching `Cargo.toml` at that commit. Approve
   `plugin-release`, then `registry-request` to submit for catalog review.
   Only the first attempt can publish or submit.
3. On failure, inspect the release and uploads. Search open and closed requests.
   [Submit manually](https://github.com/Smithplates/rusty-smithy-plugin-registry/blob/main/docs/publisher.md)
   only for a verified release with no request. Never move tags or replace
   assets. Use a new version for changed bytes.
