//! Helpers for the operations explicitly selected by `derive`.

use crate::{field_ident, method_ident, operation_ident};
use proc_macro2::{Ident, TokenStream};
use quote::format_ident;
use serde_json::Value;
use smithplates::{model, sql_ir};
use smithplates_cli::{Command, Plan, Source};

mod http;
mod sqlite;

pub fn generate(model: &Value, plan: &Plan) -> Result<String, String> {
    if plan.commands.iter().all(|c| c.source == Source::Explicit) {
        return Ok(String::new());
    }
    let model = model::normalize(model)?;
    let schema = if plan.commands.iter().any(|c| c.source == Source::Sqlite) {
        sql_ir::extract(&model, &model::services(&model, model::SQL)?)?
    } else {
        sql_ir::Schema::default()
    };
    let mut helpers = TokenStream::new();
    for command in &plan.commands {
        let helper = match command.source {
            Source::Explicit => continue,
            Source::Http => http::generate(&model, command),
            Source::Sqlite => sqlite::generate(&schema, command),
        };
        helpers.extend(helper.map_err(|error| format!("{}: {error}", command.operation))?);
    }
    let file = syn::parse2(helpers).map_err(|e| format!("invalid generated adapters: {e}"))?;
    Ok(prettyplease::unparse(&file))
}

fn names(command: &Command, suffix: &str) -> (Ident, Ident, Ident) {
    let operation = operation_ident(&command.operation);
    let method = method_ident(&command.operation);
    (
        format_ident!("{method}_{suffix}"),
        format_ident!("{operation}Input"),
        format_ident!("{operation}Output"),
    )
}

fn member(name: &str) -> Ident {
    format_ident!("{}", field_ident(name))
}
