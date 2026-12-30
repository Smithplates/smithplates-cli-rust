use reqwest::blocking::Client;
use std::{env, process::ExitCode, time::Duration};

pub mod cli {
    include!(concat!(env!("ADAPTERS_DIR"), "/http/cli.rs"));
}

struct Catalog;

fn connect() -> Result<(Client, String), String> {
    let base_url = env::var("CATALOG_URL").map_err(|_| "set CATALOG_URL")?;
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|_| "could not create HTTP client")?;
    Ok((client, base_url))
}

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

fn main() -> ExitCode {
    cli::run_env(&mut Catalog)
}
