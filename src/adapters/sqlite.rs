use super::{member, names};
use proc_macro2::TokenStream;
use quote::quote;
use smithplates::sql_ir::{Query, Schema};
use smithplates_cli::{Command, Kind};
use std::collections::BTreeSet;

pub(super) fn generate(schema: &Schema, command: &Command) -> Result<TokenStream, String> {
    let Some(query @ Query::SelectOne { from, joins, keys }) =
        schema.queries.get(&command.operation)
    else {
        return Err("SQLite requires @sqlDeriveSelectOne".into());
    };
    if !joins.is_empty() {
        return Err("SQLite joins are unsupported".into());
    }
    let table = &schema.tables[&from.id];
    if command.inputs.len() != keys.len() || command.outputs.len() != table.columns.len() {
        return Err(format!("expected all keys and columns of {}", table.id));
    }

    let mut seen = BTreeSet::new();
    let mut columns = Vec::new();
    let mut fields = Vec::new();
    for (index, column) in table.columns.iter().enumerate() {
        if !seen.insert(column.name.to_ascii_lowercase()) {
            return Err(format!("duplicate SQLite column {:?}", column.name));
        }
        let output = command
            .outputs
            .iter()
            .find(|f| f.name == column.member)
            .ok_or_else(|| format!("missing output member {}", column.member))?;
        if column.json
            || !matches!(
                output.kind,
                Kind::String | Kind::Boolean | Kind::Integer | Kind::Long | Kind::Blob
            )
        {
            return Err(format!("unsupported SQLite column {}", column.member));
        }
        let field = member(&output.name);
        // Qualify names so a missing column cannot become a SQLite string literal.
        columns.push(format!("t.{}", quoted(&column.name)?));
        fields.push(quote! { #field: row.get(#index)? });
    }

    let mut predicates = Vec::new();
    let mut params = Vec::new();
    for key in query.bound_members() {
        let column = table
            .member(key)
            .ok_or_else(|| format!("missing key {key}"))?;
        if !command
            .inputs
            .iter()
            .any(|i| i.field.name == key && i.field.required)
        {
            return Err(format!("expected required key input {key}"));
        }
        predicates.push(format!("t.{} = ?", quoted(&column.name)?));
        params.push(member(key));
    }
    let sql = format!(
        "SELECT {} FROM {} AS t WHERE {}",
        columns.join(", "),
        quoted(&table.name)?,
        predicates.join(" AND "),
    );
    let (function, input, output) = names(command, "sqlite");
    Ok(quote! {
        pub fn #function(connection: &::rusqlite::Connection, input: #input) -> Result<#output, String> {
            connection.query_one(
                #sql,
                ::rusqlite::params![#(input.#params),*],
                |row| Ok(#output { #(#fields),* }),
            ).map_err(|error| format!("SQLite query failed: {error}"))
        }
    })
}

fn quoted(name: &str) -> Result<String, String> {
    if name.contains('\0') {
        return Err("SQLite identifiers cannot contain NUL".into());
    }
    Ok(format!("\"{}\"", name.replace('"', "\"\"")))
}
