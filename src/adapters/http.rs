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
                let append = quote! { url.query_pairs_mut().append_pair(#key, #text); };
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
    Ok(quote! {
        {
            let mut segments = url.path_segments_mut().map_err(|_| "invalid HTTP base path")?;
            segments.pop_if_empty();
            #path
        }
        #queries
    })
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
            // URL path setters silently drop dot segments and some control characters.
            segments.extend(quote! {
                let label: &str = #text;
                if matches!(label, "" | "." | "..") || label.chars().any(char::is_control) {
                    return Err(#error.into());
                }
                segments.push(label);
            });
        } else if uri == "/"
            || (!matches!(part, "" | "." | "..")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b)))
        {
            segments.extend(quote! { segments.push(#part); });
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
    for field in &command.outputs {
        check_traits(&shape["members"][&field.name], &[])
            .map_err(|e| format!("{}: {e}", field.name))?;
        if !json_kind(&field.kind) {
            return Err(format!("{}: HTTP blob decoding is unsupported", field.name));
        }
    }
    Ok(quote! {
        let object: ::serde_json::Map<String, ::serde_json::Value> =
            ::serde_json::from_reader(::std::io::BufReader::new(response))
                .map_err(|_| "expected an HTTP JSON object")?;
        ::serde_json::from_value(::serde_json::Value::Object(object))
            .map_err(|_| concat!("invalid HTTP JSON response for ", stringify!(#output)).to_owned())
    })
}

fn json_kind(kind: &Kind) -> bool {
    match kind {
        Kind::List(item) => json_kind(item),
        Kind::Blob => false,
        _ => true,
    }
}
