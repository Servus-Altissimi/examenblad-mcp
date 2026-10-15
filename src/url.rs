use chrono::{Datelike, NaiveDate};
use reqwest::Url;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The six school types examenblad.nl publishes exams for. The `sector` facet
/// code and the URL path segment both come from the live site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Level {
    #[serde(rename = "vwo")]
    Vwo,
    #[serde(rename = "havo")]
    Havo,
    #[serde(rename = "vmbo-bb")]
    VmboBb,
    #[serde(rename = "vmbo-kb")]
    VmboKb,
    #[serde(rename = "vmbo-gl")]
    VmboGl,
    #[serde(rename = "vmbo-tl")]
    VmboTl,
}

impl Level {
    pub const ALL: [Level; 6] = [Level::Vwo, Level::Havo, Level::VmboBb, Level::VmboKb, Level::VmboGl, Level::VmboTl];

    /// The `sector[N]=N` facet code the site filters the rooster by.
    pub fn sector(self) -> u8 {
        match self {
            Level::Havo => 11,
            Level::Vwo => 12,
            Level::VmboBb => 13,
            Level::VmboKb => 14,
            Level::VmboGl => 15,
            Level::VmboTl => 16,
        }
    }

    /// The URL path segment (`/{year}/{segment}`).
    pub fn segment(self) -> &'static str {
        match self {
            Level::Vwo => "vwo",
            Level::Havo => "havo",
            Level::VmboBb => "vmbo-bb",
            Level::VmboKb => "vmbo-kb",
            Level::VmboGl => "vmbo-gl",
            Level::VmboTl => "vmbo-tl",
        }
    }

    /// The level named by a path's level segment, if any.
    pub fn from_segment(segment: &str) -> Option<Level> {
        Level::ALL.into_iter().find(|l| l.segment() == segment)
    }
}

const MIN_YEAR: u32 = 2018;
const MAX_YEAR: u32 = 2030;

/// The exam year examenblad.nl serves by default. It runs ahead of the calendar:
/// the new year's pages publish around August, so August onward counts as the
/// next exam year.
pub fn current_exam_year(today: NaiveDate) -> u32 {
    let year = today.year() as u32;
    if today.month() >= 8 { year + 1 } else { year }
}

/// Accepts a year in the range examenblad.nl publishes, so an out-of-range year
/// fails here instead of 404-ing upstream.
pub fn check_year(year: u32) -> Result<u32, String> {
    if (MIN_YEAR..=MAX_YEAR).contains(&year) {
        Ok(year)
    } else {
        Err(format!("year {year} is out of range; examenblad.nl covers {MIN_YEAR} to {MAX_YEAR}"))
    }
}

// robots.txt forbids these; a faithful client never fetches them.
const DENIED: [&str; 10] =
    ["/zoeken", "/search", "/admin", "/user/", "/node/", "/comment/", "/filter/", "/core/", "/profiles/", "/index.php"];

/// Resolves a caller-supplied path or absolute URL against `base`, accepting
/// only the examenblad host over https and refusing robots-disallowed paths.
/// Returns an absolute URL without a fragment. Everything else is refused, so a
/// caller cannot point the server at another host or a disallowed path.
pub fn clean_url(base: &str, raw: &str) -> Result<String, String> {
    let base = Url::parse(base).map_err(|e| format!("base url is invalid: {e}"))?;
    let base_host = base.host_str().unwrap_or_default();
    let raw = raw.trim();

    let url = match Url::parse(raw) {
        Ok(url) => url,
        // A bare path is resolved against the base; an absolute URL is taken as is.
        Err(_) if raw.starts_with('/') => base.join(raw).map_err(|e| format!("{raw:?} is not a valid path: {e}"))?,
        Err(e) => return Err(format!("{raw:?} is not a URL or an absolute path: {e}")),
    };

    let host = url.host_str().unwrap_or_default();
    if url.scheme() != base.scheme()
        || !same_host(host, base_host)
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(format!("{raw:?} is not on {}://{base_host}", base.scheme()));
    }
    if let Some(prefix) = DENIED.iter().find(|p| url.path().starts_with(**p)) {
        return Err(format!("{raw:?} is disallowed by robots.txt ({prefix})"));
    }

    let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
    Ok(format!("{}://{host}{}{query}", url.scheme(), url.path()))
}

/// Two hosts match if they differ only by a leading `www.`.
pub(crate) fn same_host(a: &str, b: &str) -> bool {
    let strip = |h: &str| h.strip_prefix("www.").unwrap_or(h).to_string();
    strip(a) == strip(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://www.examenblad.nl";

    #[test]
    fn year_runs_ahead_from_august() {
        assert_eq!(current_exam_year(NaiveDate::from_ymd_opt(2026, 10, 15).unwrap()), 2027);
        assert_eq!(current_exam_year(NaiveDate::from_ymd_opt(2027, 5, 14).unwrap()), 2027);
        assert_eq!(current_exam_year(NaiveDate::from_ymd_opt(2027, 7, 31).unwrap()), 2027);
        assert_eq!(current_exam_year(NaiveDate::from_ymd_opt(2027, 8, 1).unwrap()), 2028);
    }

    #[test]
    fn rejects_year_out_of_range() {
        assert!(check_year(2017).is_err());
        assert!(check_year(2031).is_err());
        assert_eq!(check_year(2027), Ok(2027));
    }

    #[test]
    fn level_sector_and_segment_round_trip() {
        for level in Level::ALL {
            assert_eq!(Level::from_segment(level.segment()), Some(level));
        }
        assert_eq!(Level::Vwo.sector(), 12);
        assert_eq!(Level::Havo.sector(), 11);
        assert_eq!(Level::from_segment("gymnasium"), None);
    }

    #[test]
    fn accepts_examenblad_urls_and_paths() {
        assert_eq!(clean_url(BASE, "/2027/vwo").unwrap(), "https://www.examenblad.nl/2027/vwo");
        assert_eq!(
            clean_url(BASE, "https://www.examenblad.nl/2027/examenrooster?sector%5B12%5D=12#top").unwrap(),
            "https://www.examenblad.nl/2027/examenrooster?sector%5B12%5D=12"
        );
        // A bare examenblad.nl (no www) is the same site.
        assert_eq!(clean_url(BASE, "https://examenblad.nl/2027/havo").unwrap(), "https://examenblad.nl/2027/havo");
    }

    #[test]
    fn refuses_foreign_denied_and_insecure() {
        for raw in [
            "http://www.examenblad.nl/2027/vwo",
            "https://examenblad.nl.evil.example/2027/vwo",
            "https://www.examenblad.nl:8443/2027/vwo",
            "https://user@www.examenblad.nl/2027/vwo",
            "https://169.254.169.254/2027/vwo",
            "https://www.examenblad.nl/zoeken?q=wiskunde",
            "https://www.examenblad.nl/user/login",
            "ftp://www.examenblad.nl/2027/vwo",
        ] {
            assert!(clean_url(BASE, raw).is_err(), "{raw} should be refused");
        }
    }
}
