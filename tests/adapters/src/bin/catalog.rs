use reqwest::blocking::Client;
use std::{env, process::ExitCode, time::Duration};

pub mod cli {
    include!(concat!(env!("ADAPTERS_DIR"), "/http/cli.rs"));
}

struct Catalog {
    client: Client,
    base_url: String,
}

impl cli::Handler for Catalog {
    fn get_item(&mut self, input: cli::GetItemInput) -> Result<cli::GetItemOutput, String> {
        cli::get_item_http(&self.client, &self.base_url, input)
    }
}

fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let mut app = Catalog {
        client: Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()?,
        base_url: env::var("CATALOG_URL")?,
    };
    Ok(cli::run_env(&mut app))
}
