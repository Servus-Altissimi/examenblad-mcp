use reqwest::Url;
use schemars::JsonSchema;
use scraper::Html;
use serde::Serialize;

use crate::dom::{sel, text};

/// A subject on a level's vakken list.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Subject {
    pub name: String,
    /// False for subjects with only a school exam ("alleen schoolexamen").
    pub central_exam: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Path of the subject page; pass it to `page`.
    pub path: String,
}

/// A subject category and the path of its page.
#[derive(Debug, Clone, PartialEq)]
pub struct CategoryLink {
    pub name: String,
    pub path: String,
}

fn path_of(href: &str) -> String {
    Url::parse(href).map(|u| u.path().to_string()).unwrap_or_else(|_| href.to_string())
}

fn segments(path: &str) -> Vec<&str> {
    path.split(['?', '#']).next().unwrap_or(path).trim_matches('/').split('/').filter(|s| !s.is_empty()).collect()
}

/// The category links on a level's `/vakken` page
/// (`/{year}/{level}/vakken/{category}`).
pub fn categories(html: &str) -> Vec<CategoryLink> {
    let doc = Html::parse_document(html);
    let mut out: Vec<CategoryLink> = Vec::new();
    for a in doc.select(&sel("a[href]")) {
        let Some(href) = a.value().attr("href") else { continue };
        let path = path_of(href);
        let seg = segments(&path);
        if seg.len() == 4 && seg[2] == "vakken" {
            let name = text(a);
            if !name.is_empty() && !out.iter().any(|c| c.path == path) {
                out.push(CategoryLink { name, path });
            }
        }
    }
    out
}

/// The subjects on a category page (`/{year}/{level}/vakken/{category}/{subject}`).
pub fn subjects(html: &str) -> Vec<Subject> {
    let doc = Html::parse_document(html);
    let mut out: Vec<Subject> = Vec::new();
    for a in doc.select(&sel("a[href]")) {
        let Some(href) = a.value().attr("href") else { continue };
        let path = path_of(href);
        let seg = segments(&path);
        if seg.len() == 5 && seg[2] == "vakken" {
            let raw = text(a);
            if raw.is_empty() || out.iter().any(|s| s.path == path) {
                continue;
            }
            let central_exam = !raw.to_lowercase().contains("alleen schoolexamen");
            let name = raw.strip_suffix("(alleen schoolexamen)").unwrap_or(&raw).trim_end().to_string();
            out.push(Subject { name, central_exam, category: None, path });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"<ul>
      <a href="/2027/vwo/vakken/exacte-vakken">Exacte vakken</a>
      <a href="/2027/vwo/vakken/talen">Talen</a>
      <a href="/2027/vwo/vakken/exacte-vakken">Exacte vakken</a>
    </ul>"#;

    const CATEGORY: &str = r#"<ul>
      <a href="/2027/vwo/vakken/exacte-vakken">Exacte vakken</a>
      <a href="/2027/vwo/vakken/exacte-vakken/biologie-vwo">Biologie vwo</a>
      <a href="/2027/vwo/vakken/exacte-vakken/informatica-vwo">Informatica vwo (alleen schoolexamen)</a>
      <a href="/2027/vwo/vakken/exacte-vakken/wiskunde-b-vwo">Wiskunde B vwo</a>
    </ul>"#;

    #[test]
    fn lists_unique_categories() {
        let cats = categories(INDEX);
        assert_eq!(cats.len(), 2);
        assert_eq!(cats[0].name, "Exacte vakken");
        assert_eq!(cats[0].path, "/2027/vwo/vakken/exacte-vakken");
    }

    #[test]
    fn reads_subjects_and_central_exam_flag() {
        let subs = subjects(CATEGORY);
        assert_eq!(subs.len(), 3, "the category self-link is not a subject");
        let bio = subs.iter().find(|s| s.name == "Biologie vwo").unwrap();
        assert!(bio.central_exam);
        assert_eq!(bio.path, "/2027/vwo/vakken/exacte-vakken/biologie-vwo");
        let inf = subs.iter().find(|s| s.name == "Informatica vwo").unwrap();
        assert!(!inf.central_exam, "alleen schoolexamen has no central exam");
    }

    #[test]
    fn keeps_parentheses_in_names() {
        let subs = subjects(
            r#"<a href="/2027/havo/vakken/kunstvakken-lo/kunst-algemeen-havo">Kunst (algemeen) havo</a>
            <a href="/2027/havo/vakken/kunstvakken-lo/lo1-havo">Lichamelijke opvoeding (gemeenschappelijk deel) havo <em>(alleen schoolexamen)</em></a>"#,
        );
        assert_eq!(subs[0].name, "Kunst (algemeen) havo");
        assert!(subs[0].central_exam);
        assert_eq!(subs[1].name, "Lichamelijke opvoeding (gemeenschappelijk deel) havo");
        assert!(!subs[1].central_exam);
    }
}
