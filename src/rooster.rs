use schemars::JsonSchema;
use scraper::Html;
use serde::Serialize;

use crate::{
    Level,
    dom::{sel, text},
};

/// One exam sitting on the central-exam timetable.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Exam {
    /// The timetable group, e.g. "cse 1e tijdvak".
    pub period: String,
    /// ISO date (YYYY-MM-DD) read from the day's `data-date`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// The day label as shown, e.g. "Vrijdag 14 mei 2027".
    pub day: String,
    pub subject: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<Level>,
    /// Time span "HH:MM - HH:MM"; absent for school-scheduled components.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
}

/// Parses the timetable page into one row per subject sitting. A subject cell
/// may hold several links (a variant like "Cariben"); each becomes its own row.
pub fn parse(html: &str) -> Vec<Exam> {
    let doc = Html::parse_document(html);
    let period_sel = sel("details.view-exam-date-overview__rows");
    let title_sel = sel("h2.view-exam-date-overview__rows-title");
    let day_sel = sel("details[data-date]");
    let summary_sel = sel("summary");
    let row_sel = sel("table tr");
    let td_sel = sel("td");
    let a_sel = sel("a");

    let mut exams = Vec::new();
    for period in doc.select(&period_sel) {
        let period_name = period.select(&title_sel).next().map(text).unwrap_or_default();
        for day in period.select(&day_sel) {
            let date = day.value().attr("data-date").map(str::to_string);
            let day_label = day.select(&summary_sel).next().map(text).unwrap_or_default();
            for row in day.select(&row_sel) {
                let time = row.select(&td_sel).next().map(text).filter(|t| is_time(t));
                for anchor in row.select(&a_sel) {
                    let subject = text(anchor);
                    if subject.is_empty() {
                        continue;
                    }
                    let level = anchor.value().attr("href").and_then(level_in_path);
                    exams.push(Exam {
                        period: period_name.clone(),
                        date: date.clone(),
                        day: day_label.clone(),
                        subject,
                        level,
                        time: time.clone(),
                    });
                }
            }
        }
    }
    exams
}

fn is_time(t: &str) -> bool {
    t.contains(" - ") && t.chars().next().is_some_and(|c| c.is_ascii_digit())
}

/// The level named by the level segment of a subject href (`/{year}/{level}/...`).
fn level_in_path(href: &str) -> Option<Level> {
    href.split('/').find_map(Level::from_segment)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HTML: &str = r#"<html><body>
      <details class="view-exam-date-overview__rows" id="afnameperiode">
        <summary><h2 class="view-exam-date-overview__rows-title">Afnameperiode cpe vwo beeldende vakken</h2></summary>
        <details data-date="2027-05-14"><summary>Vrijdag 1 januari 2027 t/m vrijdag 14 mei 2027</summary>
          <table data-striping="1"><tbody>
            <tr><td>Schooleigen rooster</td>
                <td><a href="/2027/vwo/vakken/kunstvakken-lo/tekenen-handvaardigheid-textiele-vormgeving-vwo">Tekenen, handvaardigheid, textiele vormgeving vwo</a></td></tr>
          </tbody></table>
        </details>
      </details>
      <details class="view-exam-date-overview__rows" id="cse-1e-tijdvak">
        <summary><h2 class="view-exam-date-overview__rows-title">cse 1e tijdvak</h2></summary>
        <details data-date="2027-05-14"><summary>Vrijdag 14 mei 2027</summary>
          <table data-striping="1"><tbody>
            <tr><td>13:30 - 16:30</td>
                <td><a href="/2027/vwo/vakken/maatschappijvakken/geschiedenis-vwo">Geschiedenis vwo</a></td></tr>
            <tr><td>09:00 - 12:00</td>
                <td><a href="/2027/havo/vakken/talen/engels-havo">Engels havo</a></td></tr>
          </tbody></table>
        </details>
        <details data-date="2027-05-18"><summary>Maandag 18 mei 2027</summary>
          <table data-striping="1"><tbody>
            <tr><td>13:30 - 16:30</td>
                <td><a href="/2027/vwo/vakken/exacte-vakken/wiskunde-b-vwo">Wiskunde B vwo</a>
                    <a href="/2027/vwo/vakken/exacte-vakken/wiskunde-c-vwo">Wiskunde C vwo</a></td></tr>
          </tbody></table>
        </details>
      </details>
    </body></html>"#;

    #[test]
    fn parses_periods_dates_levels() {
        let exams = parse(HTML);
        let gesch = exams.iter().find(|e| e.subject == "Geschiedenis vwo").unwrap();
        assert_eq!(gesch.period, "cse 1e tijdvak");
        assert_eq!(gesch.date.as_deref(), Some("2027-05-14"));
        assert_eq!(gesch.day, "Vrijdag 14 mei 2027");
        assert_eq!(gesch.level, Some(Level::Vwo));
        assert_eq!(gesch.time.as_deref(), Some("13:30 - 16:30"));

        let engels = exams.iter().find(|e| e.subject == "Engels havo").unwrap();
        assert_eq!(engels.level, Some(Level::Havo));
    }

    #[test]
    fn school_scheduled_row_has_no_time() {
        let exams = parse(HTML);
        let tekenen = exams.iter().find(|e| e.subject.starts_with("Tekenen")).unwrap();
        assert_eq!(tekenen.time, None);
        assert_eq!(tekenen.period, "Afnameperiode cpe vwo beeldende vakken");
    }

    #[test]
    fn two_subjects_in_one_cell_are_two_rows() {
        let exams = parse(HTML);
        let same_day: Vec<&str> =
            exams.iter().filter(|e| e.date.as_deref() == Some("2027-05-18")).map(|e| e.subject.as_str()).collect();
        assert_eq!(same_day, ["Wiskunde B vwo", "Wiskunde C vwo"]);
    }
}
