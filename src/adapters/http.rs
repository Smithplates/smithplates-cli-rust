use super::{member, names};
use proc_macro2::{Ident, TokenStream};
use quote::quote;
use serde_json::Value;
use smithplates_cli::{Command, Kind};
use std::collections::{BTreeMap, BTreeSet};

const HTTP: &str = "smithy.api#http";
const LABEL: &str = "smithy.api#httpLabel";
const QUERY: &str = "smithy.api#httpQuery";

pub(super) fn generate(model: &Value, command: &Command) -> Result<TokenStream, String> {
    let op = &model["shapes"][&command.operation];
    check_traits(op, &[HTTP])?;
    let http = &op["traits"][HTTP];
    if http["method"] != "GET" {
        return Err("HTTP requires @http(method: \"GET\", ...)".into());
    }
    let uri = http["uri"].as_str().ok_or("missing @http URI")?;
    let status = match http.get("code") {
        Some(code) => code
            .as_u64()
            .filter(|n| (200..300).contains(n))
            .ok_or("expected a 2xx @http code")? as u16,
        None => 200,
    };
    let (function, input, output) = names(command, "http");
    let arg = if command.inputs.is_empty() {
        quote!(_input)
    } else {
        quote!(input)
    };
    let request = request(shape(model, op, "input")?, command, uri)?;
    let decode = response(shape(model, op, "output")?, command, status, &output)?;
    Ok(quote! {
        pub fn #function(
            client: &::reqwest::blocking::Client, base_url: &str, #arg: #input,
        ) -> Result<#output, String> {
            let mut url = ::reqwest::Url::parse(base_url).map_err(|_| "invalid HTTP base URL")?;
            if !matches!(url.scheme(), "http" | "https") || !url.has_host()
                || !url.username().is_empty() || url.password().is_some()
                || url.query().is_some() || url.fragment().is_some()
            {
                return Err("expected an HTTP(S) base URL without credentials, query or fragment".into());
            }
            #request
            let response = client.get(url).send()
                .map_err(|error| format!("HTTP request failed: {}", error.without_url()))?;
            if response.status().as_u16() != #status {
                return Err(format!("unexpected HTTP status {}, expected {}", response.status(), #status));
            }
            #decode
        }
    })
}

fn shape<'a>(model: &'a Value, op: &Value, slot: &str) -> Result<&'a Value, String> {
    let id = op[slot]["target"]
        .as_str()
        .ok_or_else(|| format!("missing {slot}"))?;
    let shape = &model["shapes"][id];
    if shape["type"] != "structure" {
        return Err(format!("expected a structure for {slot} {id}"));
    }
    check_traits(shape, &[])?;
    Ok(shape)
}

fn check_traits(node: &Value, allowed: &[&str]) -> Result<(), String> {
    for (id, _) in node["traits"].as_object().into_iter().flatten() {
        let wire = id.starts_with("smithy.api#http")
            || id.starts_with("smithplates.codegen.http#")
            || matches!(
                id.as_str(),
                "smithy.api#endpoint"
                    | "smithy.api#hostLabel"
                    | "smithy.api#jsonName"
                    | "smithy.api#nestedProperties"
                    | "smithy.api#default"
            );
        if wire && !allowed.contains(&id.as_str()) {
            return Err(format!("unsupported HTTP trait {id}"));
        }
    }
    Ok(())
}

fn request(input: &Value, command: &Command, uri: &str) -> Result<TokenStream, String> {
    let mut labels = BTreeMap::new();
    let mut queries = TokenStream::new();
    let mut seen = BTreeSet::new();
    for arg in &command.inputs {
        let name = &arg.field.name;
        let node = &input["members"][name];
        check_traits(node, &[LABEL, QUERY]).map_err(|e| format!("{name}: {e}"))?;
        if !matches!(
            arg.field.kind,
            Kind::String | Kind::Boolean | Kind::Byte | Kind::Short | Kind::Integer | Kind::Long
        ) {
            return Err(format!(
                "{name}: expected a scalar label or query parameter"
            ));
        }
        let field = member(name);
        let value = if arg.field.required {
            quote!(input.#field)
        } else {
            quote!(value)
        };
        let text = if arg.field.kind == Kind::String {
            quote!(#value.as_str())
        } else {
            quote!(&#value.to_string())
        };
        match (node["traits"].get(LABEL), node["traits"].get(QUERY)) {
            (Some(Value::Object(label)), None) if label.is_empty() && arg.field.required => {
                labels.insert(name.as_str(), text);
            }
            (None, Some(Value::String(key))) if !key.is_empty() => {
                if !seen.insert(key) {
                    return Err(format!("duplicate @httpQuery name {key:?}"));
                }
                let append = quote! {
                    if !query.is_empty() {
                        query.push('&');
                    }
                    push_encoded(&mut query, #key);
                    query.push('=');
                    push_encoded(&mut query, #text);
                };
                queries.extend(if arg.field.required {
                    append
                } else {
                    quote! { if let Some(value) = &input.#field { #append } }
                });
            }
            _ => {
                return Err(format!(
                    "{name}: expected a required @httpLabel or one @httpQuery"
                ));
            }
        }
    }
    let path = path_segments(uri, labels)?;
    let encoder = (!command.inputs.is_empty()).then(component_encoder);
    let query = (!queries.is_empty()).then(|| {
        quote! {
            let mut query = String::new();
            #queries
            if !query.is_empty() {
                url.set_query(Some(&query));
            }
        }
    });
    Ok(quote! {
        #encoder
        let mut path = url.path().strip_suffix('/').unwrap_or(url.path()).to_owned();
        #path
        url.set_path(&path);
        #query
    })
}

// Smithy components use the RFC 3986 unreserved set. set_path and set_query
// preserve the resulting escapes, including any already in the base path.
fn component_encoder() -> TokenStream {
    quote! {
        fn push_encoded(dest: &mut String, value: &str) {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            for byte in value.bytes() {
                if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                    dest.push(char::from(byte));
                } else {
                    dest.push('%');
                    dest.push(char::from(HEX[usize::from(byte >> 4)]));
                    dest.push(char::from(HEX[usize::from(byte & 15)]));
                }
            }
        }
    }
}

fn path_segments(
    uri: &str,
    mut labels: BTreeMap<&str, TokenStream>,
) -> Result<TokenStream, String> {
    let path = uri
        .strip_prefix('/')
        .ok_or("expected an absolute @http path")?;
    let mut segments = TokenStream::new();
    for part in path.split('/') {
        if let Some(name) = part.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            let text = labels
                .remove(name)
                .ok_or_else(|| format!("unknown, repeated or greedy URI label {part}"))?;
            let error = format!("invalid HTTP path label {name}");
            // URL parsers normalize dot segments even when percent-encoded.
            segments.extend(quote! {
                let label: &str = #text;
                if matches!(label, "" | "." | "..") {
                    return Err(#error.into());
                }
                path.push('/');
                push_encoded(&mut path, label);
            });
        } else if uri == "/" {
            segments.extend(quote! { path.push('/'); });
        } else if !matches!(part, "" | "." | "..")
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b))
        {
            let literal = format!("/{part}");
            segments.extend(quote! { path.push_str(#literal); });
        } else {
            return Err(format!("unsupported @http URI segment {part:?}"));
        }
    }
    if let Some((name, _)) = labels.first_key_value() {
        return Err(format!("unused @httpLabel {name}"));
    }
    Ok(segments)
}

fn response(
    shape: &Value,
    command: &Command,
    status: u16,
    output: &Ident,
) -> Result<TokenStream, String> {
    if command.outputs.is_empty() {
        return Ok(quote! { Ok(#output {}) });
    }
    if matches!(status, 204 | 205) {
        return Err(format!("HTTP {status} cannot return a JSON object"));
    }
    let mut checks = TokenStream::new();
    for field in &command.outputs {
        // Request-only traits have no effect when the same shape is a response.
        check_traits(&shape["members"][&field.name], &[LABEL, QUERY])
            .map_err(|e| format!("{}: {e}", field.name))?;
        if !json_kind(&field.kind) {
            return Err(format!("{}: HTTP blob decoding is unsupported", field.name));
        }
        let name = member(&field.name);
        let invalid = match &field.kind {
            Kind::Float | Kind::Double if field.required => quote! { !decoded.#name.is_finite() },
            Kind::Float | Kind::Double => quote! { decoded.#name.is_some_and(|v| !v.is_finite()) },
            Kind::List(item) if matches!(**item, Kind::Float | Kind::Double) => {
                let flatten = (!field.required).then(|| quote!(.flatten()));
                quote! { decoded.#name.iter() #flatten .any(|v| !v.is_finite()) }
            }
            _ => continue,
        };
        let error = format!("non-finite HTTP JSON value in {}", field.name);
        checks.extend(quote! { if #invalid { return Err(#error.into()); } });
    }
    Ok(quote! {
        let object: ::serde_json::Map<String, ::serde_json::Value> =
            ::serde_json::from_reader(::std::io::BufReader::new(response))
                .map_err(|_| "expected an HTTP JSON object")?;
        let decoded: #output = ::serde_json::from_value(::serde_json::Value::Object(object))
            .map_err(|_| concat!("invalid HTTP JSON response for ", stringify!(#output)))?;
        #checks
        Ok(decoded)
    })
}

fn json_kind(kind: &Kind) -> bool {
    match kind {
        Kind::List(item) => json_kind(item),
        Kind::Blob => false,
        _ => true,
    }
}
