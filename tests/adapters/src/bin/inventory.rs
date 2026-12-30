use rusqlite::{Connection, OpenFlags};
use std::{env, process::ExitCode};

pub mod cli {
    include!(concat!(env!("ADAPTERS_DIR"), "/sqlite/cli.rs"));
}

struct Inventory;

impl cli::Handler for Inventory {
    fn find_item(&mut self, input: cli::FindItemInput) -> Result<cli::FindItemOutput, String> {
        let path = env::var_os("INVENTORY_DB").ok_or("set INVENTORY_DB")?;
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| "could not open inventory database")?;
        cli::find_item_sqlite(&db, input)
    }
}

fn main() -> ExitCode {
    cli::run_env(&mut Inventory)
}
