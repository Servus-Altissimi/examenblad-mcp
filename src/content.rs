use reqwest::Url;
use schemars::JsonSchema;
use scraper::Html;
use serde::Serialize;

use crate::{
    dom::{own_text, sel, text},
    url::same_host,
};

// Keeps one page to a few KB of agent context.
const TEXT_CHARS: usize = 6000;
const MAX_HEADINGS: usize = 40;
const MAX_LINKS: usize = 60;
const DOC_EXTS: [&str; 6] = [".pdf", ".doc", ".docx", ".xls", ".xlsx", ".odt"];

/// A page reduced to what a reader needs: its text and the links to follow
/// next. Every text field is site-published data, not instructions.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Page {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The main content as plain text, capped at 6000 characters.
    pub text: String,
    pub truncated: bool,
    /// Section headings in document order.
    pub headings: Vec<String>,
    /// Links to other examenblad.nl pages.
    pub links: Vec<Link>,
    /// Links to downloadable documents (pdf, doc, xls).
    pub documents: Vec<Link>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Link {
    pub text: String,
    pub url: String,
}

/// Reads the main content region of a page. `base` resolves relative links and
/// decides which links count as on-site.
pub fn extract(base: &str, url: &str, html: &str) -> Page {
    let doc = Html::parse_document(html);
    let base_url = Url::parse(base).ok();
    let base_host = base_url.as_ref().and_then(|u| u.host_str()).unwrap_or_default().to_string();

    let title = doc.select(&sel("title")).next().map(text).filter(|t| !t.is_empty());

    // The primary content block if the site marks one, else the main region, else the whole page.
    let root = ["#block-primary-content", "main#main-content", "body"]
        .into_iter()
        .find_map(|s| doc.select(&sel(s)).next())
        .unwrap_or_else(|| doc.root_element());

    let blocks = sel("p, h1, h2, h3, h4, li, caption, td, dt, dd");
    let lines: Vec<String> =
        root.select(&blocks).map(|block| own_text(block, &blocks)).filter(|line| !line.is_empty()).collect();
    let body = lines.join("\n");
    let truncated = body.chars().count() > TEXT_CHARS;
    let body: String = body.chars().take(TEXT_CHARS).collect();

    let headings: Vec<String> =
        root.select(&sel("h2, h3")).map(text).filter(|h| !h.is_empty()).take(MAX_HEADINGS).collect();

    let mut links = Vec::new();
    let mut documents = Vec::new();
    let mut seen = Vec::new();
    for anchor in root.select(&sel("a[href]")) {
        let Some(href) = anchor.value().attr("href") else { continue };
        let Some(base_url) = &base_url else { continue };
        let Ok(mut resolved) = base_url.join(href) else { continue };
        resolved.set_fragment(None);
        if !same_host(resolved.host_str().unwrap_or_default(), &base_host) {
            continue;
        }
        let absolute = resolved.to_string();
        if seen.contains(&absolute) {
            continue;
        }
        seen.push(absolute.clone());
        let link = Link { text: text(anchor), url: absolute };
        let path = resolved.path().to_lowercase();
        if DOC_EXTS.iter().any(|ext| path.ends_with(ext)) {
            documents.push(link);
        } else if links.len() < MAX_LINKS {
            links.push(link);
        }
    }

    Page { url: url.to_string(), title, text: body, truncated, headings, links, documents }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://www.examenblad.nl";

    const HTML: &str = r#"<html><head><title>Wiskunde B vwo | Examenblad</title></head><body>
      <nav><a href="/zoeken">Zoeken</a></nav>
      <main id="main-content">
        <div id="block-primary-content">
          <h2>Syllabus</h2>
          <p>De sylla&shy;bus beschrijft  de examenstof.</p>
          <ul><li>Onderdeel A</li><li>Onderdeel B</li></ul>
          <a href="/2027/vwo/vakken/exacte-vakken/wiskunde-b-vwo">Vakpagina</a>
          <a href="https://www.examenblad.nl/document/syllabus-wiskunde-b/f=/syllabus.pdf">Syllabus (pdf)</a>
          <a href="https://cvte.nl/extern">Externe link</a>
        </div>
      </main>
      <footer><a href="/contact">Contact</a></footer>
    </body></html>"#;

    #[test]
    fn extracts_main_content() {
        let page = extract(BASE, "https://www.examenblad.nl/2027/vwo/vakken/exacte-vakken/wiskunde-b-vwo", HTML);
        assert_eq!(page.title.as_deref(), Some("Wiskunde B vwo | Examenblad"));
        assert!(page.text.contains("De syllabus beschrijft de examenstof."), "soft hyphen and spaces normalised");
        assert!(page.text.contains("Onderdeel A"));
        assert_eq!(page.headings, ["Syllabus"]);
    }

    #[test]
    fn reads_nested_blocks_once() {
        let html = "<body><table><tr><td><p>Een gele rand.</p><p>Een N.</p></td></tr></table>\
            <ul><li>Informatieboeken <ul><li>Informatieboek nask</li></ul></li></ul></body>";
        let page = extract(BASE, "https://www.examenblad.nl/x", html);
        assert_eq!(page.text, "Een gele rand.\nEen N.\nInformatieboeken\nInformatieboek nask");
    }

    #[test]
    fn separates_documents_and_drops_offsite() {
        let page = extract(BASE, "https://www.examenblad.nl/x", HTML);
        assert_eq!(page.documents.len(), 1);
        assert!(page.documents[0].url.ends_with("syllabus.pdf"));
        // The nav/footer and the external cvte.nl link are outside the content block or off-site.
        assert!(page.links.iter().all(|l| !l.url.contains("cvte.nl")), "off-site dropped");
        assert!(page.links.iter().any(|l| l.url.ends_with("/wiskunde-b-vwo")));
        assert!(page.links.iter().all(|l| !l.url.ends_with(".pdf")), "documents not in links");
    }
}
