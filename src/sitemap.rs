use reqwest::Url;

use crate::Level;

/// One `<url>` entry from the sitemap, with the facts a search filters on read
/// out of its path.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub url: String,
    pub lastmod: Option<String>,
    pub year: Option<u32>,
    pub section: Section,
    pub level: Option<Level>,
    /// The last path segment, hyphens kept; a human-readable slug.
    pub slug: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Nieuws,
    Publicaties,
    Onderwerpen,
    Vakken,
    VeelgesteldeVragen,
    /// A landing page or anything the above do not name.
    Overig,
}

impl Section {
    pub fn as_str(self) -> &'static str {
        match self {
            Section::Nieuws => "nieuws",
            Section::Publicaties => "publicaties",
            Section::Onderwerpen => "onderwerpen",
            Section::Vakken => "vakken",
            Section::VeelgesteldeVragen => "veelgestelde-vragen",
            Section::Overig => "overig",
        }
    }
}

/// Parses the `<loc>`/`<lastmod>` of every `<url>` block. The sitemap is a flat
/// machine-generated list, so a block scan is enough and needs no XML crate.
pub fn parse(xml: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<url>") {
        let Some(end) = rest[start..].find("</url>") else { break };
        let block = &rest[start..start + end];
        if let Some(loc) = tag(block, "loc") {
            entries.push(classify(loc, tag(block, "lastmod")));
        }
        rest = &rest[start + end + "</url>".len()..];
    }
    entries
}

fn tag(block: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&close)?;
    Some(block[start..start + end].trim().to_string())
}

fn classify(loc: String, lastmod: Option<String>) -> Entry {
    let path = Url::parse(&loc).map(|u| u.path().to_string()).unwrap_or_default();
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    let year = segments.first().and_then(|s| s.parse::<u32>().ok());
    let level = segments.iter().find_map(|s| Level::from_segment(s));
    let section = segments
        .iter()
        .find_map(|s| match *s {
            "nieuws" => Some(Section::Nieuws),
            "publicaties" => Some(Section::Publicaties),
            "onderwerpen" => Some(Section::Onderwerpen),
            "vakken" => Some(Section::Vakken),
            "veelgestelde-vragen" => Some(Section::VeelgesteldeVragen),
            _ => None,
        })
        .unwrap_or(Section::Overig);
    let slug = segments.last().map(|s| s.to_string()).unwrap_or_default();

    Entry { url: loc, lastmod, year, section, level, slug }
}

/// What a search narrows the sitemap by. A `None` field does not filter.
#[derive(Debug, Default)]
pub struct Filter {
    pub year: Option<u32>,
    pub section: Option<Section>,
    pub level: Option<Level>,
    /// All words must appear (case-insensitive) in the URL path.
    pub query: Option<String>,
}

/// Filters, sorts most-recent first, and returns `(total matched, the page)`.
pub fn search(entries: &[Entry], filter: &Filter, offset: usize, limit: usize) -> (usize, Vec<Entry>) {
    let words: Vec<String> =
        filter.query.as_deref().unwrap_or_default().split_whitespace().map(|w| w.to_lowercase()).collect();

    let mut matched: Vec<Entry> = entries
        .iter()
        .filter(|e| filter.year.is_none_or(|y| e.year == Some(y)))
        .filter(|e| filter.section.is_none_or(|s| e.section == s))
        .filter(|e| filter.level.is_none_or(|l| e.level == Some(l)))
        .filter(|e| {
            let haystack = e.url.to_lowercase().replace(['-', '/'], " ");
            words.iter().all(|w| haystack.contains(w))
        })
        .cloned()
        .collect();

    matched.sort_by(|a, b| b.lastmod.cmp(&a.lastmod));
    let total = matched.len();
    let page = matched.into_iter().skip(offset).take(limit).collect();
    (total, page)
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<?xml version="1.0"?><urlset>
      <url><loc>https://www.examenblad.nl/</loc><lastmod>2026-10-12T10:06:36+02:00</lastmod></url>
      <url><loc>https://www.examenblad.nl/2027/vwo/vakken/exacte-vakken/wiskunde-b-vwo</loc><lastmod>2026-09-01T00:00:00+02:00</lastmod></url>
      <url><loc>https://www.examenblad.nl/2027/nieuws/2026-09-22-septembermededeling-over-eindexamens-2027-gepubliceerd</loc><lastmod>2026-09-22T09:00:00+02:00</lastmod></url>
      <url><loc>https://www.examenblad.nl/2027/onderwerpen/vakspecifieke-informatie-wiskunde-b-havo</loc><lastmod>2026-08-15T00:00:00+02:00</lastmod></url>
      <url><loc>https://www.examenblad.nl/2026/nieuws/2025-09-10-oude-mededeling</loc><lastmod>2025-09-10T00:00:00+02:00</lastmod></url>
    </urlset>"#;

    #[test]
    fn parses_and_classifies() {
        let entries = parse(XML);
        assert_eq!(entries.len(), 5);
        let wisb = &entries[1];
        assert_eq!(wisb.year, Some(2027));
        assert_eq!(wisb.section, Section::Vakken);
        assert_eq!(wisb.level, Some(Level::Vwo));
        assert_eq!(wisb.slug, "wiskunde-b-vwo");
        assert_eq!(entries[2].section, Section::Nieuws);
        assert_eq!(entries[2].level, None);
    }

    #[test]
    fn filters_each_facet() {
        let entries = parse(XML);
        let by_year = search(&entries, &Filter { year: Some(2027), ..Default::default() }, 0, 50);
        assert_eq!(by_year.0, 3);
        let by_section = search(&entries, &Filter { section: Some(Section::Nieuws), ..Default::default() }, 0, 50);
        assert_eq!(by_section.0, 2);
        // The level filter matches a level path segment (/2027/vwo/...), not a "-havo" slug suffix.
        let by_level = search(&entries, &Filter { level: Some(Level::Vwo), ..Default::default() }, 0, 50);
        assert_eq!(by_level.0, 1);
        let havo = search(&entries, &Filter { level: Some(Level::Havo), ..Default::default() }, 0, 50);
        assert_eq!(havo.0, 0, "the havo vakspecifieke page has no level segment in its path");
    }

    #[test]
    fn query_matches_all_words_in_path() {
        let entries = parse(XML);
        let (total, page) =
            search(&entries, &Filter { query: Some("wiskunde b vwo".into()), ..Default::default() }, 0, 50);
        assert_eq!(total, 1);
        assert_eq!(page[0].slug, "wiskunde-b-vwo");
        let none = search(&entries, &Filter { query: Some("natuurkunde".into()), ..Default::default() }, 0, 50);
        assert_eq!(none.0, 0);
    }

    #[test]
    fn sorts_recent_first_and_paginates() {
        let entries = parse(XML);
        let (total, page) = search(&entries, &Filter::default(), 1, 2);
        assert_eq!(total, 5);
        assert_eq!(page.len(), 2);
        // Newest (homepage, 2026-10-12) skipped; next two by lastmod descending.
        assert_eq!(page[0].lastmod.as_deref(), Some("2026-09-22T09:00:00+02:00"));
    }
}
