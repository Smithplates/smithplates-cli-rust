//! Generate a self-contained Rust module from a projected Smithy command model.

use heck::{ToSnakeCase, ToUpperCamelCase};
use serde_json::Value;
use smithplates_cli::{Field, Plan};
use std::collections::BTreeMap;

mod adapters;
mod render;

/// Validate the entire selection before returning the contents of `cli.rs`.
pub fn generate(model: &Value, settings: &Value) -> Result<String, String> {
    let plan = smithplates_cli::plan(model, settings)?;
    validate_names(&plan)?;
    let service = settings["service"].as_str().ok_or("missing service")?;
    let mut source = render::parser(model, local_name(service), &plan)?;
    source.push_str(&adapters::generate(model, &plan)?);
    Ok(source)
}

fn local_name(id: &str) -> &str {
    id.rsplit('#').next().unwrap_or(id)
}

fn operation_ident(operation_id: &str) -> String {
    let name = local_name(operation_id).to_upper_camel_case();
    if name == "Self" || name.starts_with(|c: char| c.is_ascii_digit()) {
        format!("Op{name}")
    } else {
        name
    }
}

fn method_ident(operation_id: &str) -> String {
    field_ident(local_name(operation_id))
}

fn field_ident(name: &str) -> String {
    let mut ident = name.to_snake_case();
    if ident.starts_with(|c: char| c.is_ascii_digit()) {
        ident.insert(0, '_');
    }
    // syn accepts `gen`, which Rust reserves starting in edition 2024.
    if ident == "gen" || syn::parse_str::<syn::Ident>(&ident).is_err() {
        ident.push('_');
    }
    ident
}

fn register<'a>(
    seen: &mut BTreeMap<String, &'a str>,
    ident: String,
    original: &'a str,
) -> Result<(), String> {
    if syn::parse_str::<syn::Ident>(&ident).is_err() {
        return Err(format!("{original:?} has no usable Rust identifier"));
    }
    if let Some(previous) = seen.insert(ident.clone(), original) {
        return Err(format!(
            "{previous} and {original} both map to Rust identifier {ident}"
        ));
    }
    Ok(())
}

fn validate_fields<'a>(fields: impl Iterator<Item = &'a Field>) -> Result<(), String> {
    let mut names = BTreeMap::new();
    for field in fields {
        register(&mut names, field_ident(&field.name), &field.name)?;
    }
    Ok(())
}

fn validate_names(plan: &Plan) -> Result<(), String> {
    let mut types = BTreeMap::new();
    let mut methods = BTreeMap::new();
    for command in &plan.commands {
        let id = &command.operation;
        register(&mut types, operation_ident(id), id)?;
        register(&mut methods, method_ident(id), id)?;
        validate_fields(command.inputs.iter().map(|input| &input.field))
            .map_err(|e| format!("{id} input: {e}"))?;
        validate_fields(command.outputs.iter()).map_err(|e| format!("{id} output: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_valid_in_rust_2024() {
        assert_eq!(operation_ident("demo#ReadHTTPItem"), "ReadHttpItem");
        assert_eq!(method_ident("demo#ReadHTTPItem"), "read_http_item");
        assert_eq!(operation_ident("demo#Self"), "OpSelf");
        assert_eq!(method_ident("demo#Self"), "self_");
        assert_eq!(field_ident("type"), "type_");
        assert_eq!(field_ident("gen"), "gen_");
        assert_eq!(field_ident("_1count"), "_1count");
    }
}
