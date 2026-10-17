use examenblad::{Http, Server};
use rmcp::{ServiceExt, transport::stdio};
use tracing_subscriber::filter::LevelFilter;

const DEFAULT_BASE_URL: &str = "https://www.examenblad.nl";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // stdout carries the protocol; diagnostics go to stderr only.
    tracing_subscriber::fmt().with_writer(std::io::stderr).with_ansi(false).with_max_level(LevelFilter::WARN).init();
    let base_url = std::env::var("EXAMENBLAD_BASE_URL").unwrap_or_else(|_| DEFAULT_BASE_URL.into());
    Server::new(Http::new()?, base_url).serve(stdio()).await?.waiting().await?;
    Ok(())
}
