use scraper::{ElementRef, Selector};

pub(crate) fn sel(css: &str) -> Selector {
    Selector::parse(css).expect("static selector")
}

/// An element's text on one line, without the soft hyphens the site puts in long words.
pub(crate) fn text(element: ElementRef) -> String {
    element.text().collect::<String>().replace('\u{00ad}', "").split_whitespace().collect::<Vec<_>>().join(" ")
}
