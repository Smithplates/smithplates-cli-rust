use rusqlite::{Connection, OpenFlags};
use std::{env, process::ExitCode};

pub mod cli {
    include!(concat!(env!("ADAPTERS_DIR"), "/sqlite/cli.rs"));
}

struct Inventory(Connection);

impl cli::Handler for Inventory {
    fn find_item(&mut self, input: cli::FindItemInput) -> Result<cli::FindItemOutput, String> {
        cli::find_item_sqlite(&self.0, input)
    }
}

fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let db =
        Connection::open_with_flags(env::var("INVENTORY_DB")?, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    Ok(cli::run_env(&mut Inventory(db)))
}
