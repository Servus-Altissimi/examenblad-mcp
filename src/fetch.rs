use std::{future::Future, time::Duration};

use reqwest::header::USER_AGENT;

use crate::Error;

const TIMEOUT: Duration = Duration::from_secs(15);

// An honest identifier: this is a personal exam-lookup client, not a crawler.
// examenblad.nl blocks GPTBot; we respect that intent by fetching only what a
// tool call asks and never spidering.
const AGENT: &str = concat!(
    "examenblad-mcp/",
    env!("CARGO_PKG_VERSION"),
    " (personal exam lookup; +https://github.com/Servus-Altissimi/examenblad-mcp)"
);

/// The one network call the server makes. Tests swap in a scripted fake.
pub trait Fetch: Send + Sync + 'static {
    /// GETs the URL and returns the body of a 2xx response.
    fn get(&self, url: &str) -> impl Future<Output = Result<String, Error>> + Send;
}

/// Fetch over HTTPS, with an explicit timeout and no retries.
pub struct Http {
    client: reqwest::Client,
}

impl Http {
    pub fn new() -> Result<Self, Error> {
        let client =
            reqwest::Client::builder().timeout(TIMEOUT).build().map_err(|e| Error::Transport(e.to_string()))?;
        Ok(Self { client })
    }
}

impl Fetch for Http {
    async fn get(&self, url: &str) -> Result<String, Error> {
        let response =
            self.client.get(url).header(USER_AGENT, AGENT).send().await.map_err(|e| Error::Transport(e.to_string()))?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::Status(status.as_u16()));
        }
        response.text().await.map_err(|e| Error::Transport(e.to_string()))
    }
}
