//! examenblad.nl (Dutch central-exam information) as an MCP server.

mod content;
mod dom;
mod error;
mod fetch;
mod rooster;
mod server;
mod sitemap;
mod url;
mod vakken;

pub use error::Error;
pub use fetch::{Fetch, Http};
pub use server::Server;
pub use url::Level;
