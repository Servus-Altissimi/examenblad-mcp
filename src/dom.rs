use scraper::{ElementRef, Selector};

pub(crate) fn sel(css: &str) -> Selector {
    Selector::parse(css).expect("static selector")
}

/// An element's text on one line.
pub(crate) fn text(element: ElementRef) -> String {
    one_line(&element.text().collect::<String>())
}

/// Like [`text`], but without what belongs to a `blocks` element nested inside.
pub(crate) fn own_text(element: ElementRef, blocks: &Selector) -> String {
    let own = element.descendants().filter_map(|node| {
        let text = node.value().as_text()?;
        let block = node.ancestors().filter_map(ElementRef::wrap).find(|a| blocks.matches(a))?;
        (block.id() == element.id()).then_some(&**text)
    });
    one_line(&own.collect::<String>())
}

/// Collapses whitespace and drops the soft hyphens the site puts in long words.
fn one_line(s: &str) -> String {
    s.replace('\u{00ad}', "").split_whitespace().collect::<Vec<_>>().join(" ")
}
