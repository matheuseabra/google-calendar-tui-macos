use std::{cmp::Ordering, collections::HashMap, iter::Peekable};

#[cfg(test)]
use chrono::Duration;
use chrono::{DateTime, Local, NaiveDate};

#[cfg(test)]
const HOLIDAY_TITLE_TERMS: &[&str] = &[
    "holiday",
    "christmas",
    "new year",
    "thanksgiving",
    "memorial day",
    "labor day",
    "independence day",
    "easter",
    "good friday",
    "carnival",
    "feriado",
    "festivo",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg(test)]
pub enum EventCategory {
    Holiday,
    Birthday,
    Travel,
    Focus,
    OutOfOffice,
    Meeting,
    AllDay,
    Other,
}

#[derive(Debug, Clone)]
pub struct CalendarEvent {
    pub title: String,
    pub start: DateTime<Local>,
    pub end: Option<DateTime<Local>>,
    pub all_day: bool,
    pub calendar_name: String,
    pub source: String,
    pub location: Option<String>,
    pub has_meet: bool,
    pub calendar_id: String,
    event_id: Option<String>,
    status: Option<String>,
}

pub(crate) struct ImportedEvent<'a> {
    pub title: &'a str,
    pub start: DateTime<Local>,
    pub end: Option<DateTime<Local>>,
    pub all_day: bool,
    pub calendar_name: &'a str,
    pub source: &'a str,
    pub location: Option<&'a str>,
    pub calendar_id: &'a str,
    pub event_id: Option<&'a str>,
    pub status: Option<&'a str>,
}

impl CalendarEvent {
    pub(crate) fn new_imported(input: ImportedEvent<'_>) -> Self {
        let title = sanitize_imported_title(input.title);
        let location = input
            .location
            .map(sanitize_display_text)
            .filter(|location| !location.is_empty());

        Self {
            title,
            start: input.start,
            end: input.end,
            all_day: input.all_day,
            calendar_name: sanitize_display_text(input.calendar_name),
            source: sanitize_display_text(input.source),
            location,
            has_meet: false,
            calendar_id: sanitize_display_text(input.calendar_id),
            event_id: input
                .event_id
                .map(sanitize_display_text)
                .filter(|id| !id.is_empty()),
            status: input
                .status
                .map(sanitize_display_text)
                .filter(|status| !status.is_empty()),
        }
    }

    pub fn is_past(&self, now: DateTime<Local>) -> bool {
        self.end.unwrap_or(self.start) < now
    }

    pub fn start_date(&self) -> NaiveDate {
        self.start.date_naive()
    }

    pub fn duration_minutes(&self) -> Option<i64> {
        if self.all_day {
            return None;
        }

        let minutes = self.end?.signed_duration_since(self.start).num_minutes();
        (minutes > 0).then_some(minutes)
    }

    pub fn is_multi_day(&self) -> bool {
        let Some(end) = self.end else {
            return false;
        };

        if self.all_day {
            let one_day_after_start = self.start.date_naive().succ_opt();
            return one_day_after_start
                .map(|next_day| end.date_naive() > next_day)
                .unwrap_or(false);
        }

        end.date_naive() > self.start.date_naive()
    }

    #[cfg(test)]
    pub fn category(&self) -> EventCategory {
        if self.is_holiday() {
            EventCategory::Holiday
        } else if self.is_birthday() {
            EventCategory::Birthday
        } else if self.is_out_of_office() {
            EventCategory::OutOfOffice
        } else if self.is_focus_time() {
            EventCategory::Focus
        } else if self.is_travel() {
            EventCategory::Travel
        } else if self.has_meet {
            EventCategory::Meeting
        } else if self.all_day {
            EventCategory::AllDay
        } else {
            EventCategory::Other
        }
    }

    #[cfg(test)]
    fn is_holiday(&self) -> bool {
        contains_any(
            &[self.calendar_name.as_str(), self.source.as_str()],
            &["holiday", "holidays", "feriado", "feriados", "festivo"],
        ) || (self.all_day && contains_any(&[self.title.as_str()], HOLIDAY_TITLE_TERMS))
    }

    #[cfg(test)]
    fn is_birthday(&self) -> bool {
        contains_any(&[self.title.as_str()], &["birthday", "aniversario"])
    }

    #[cfg(test)]
    fn is_out_of_office(&self) -> bool {
        contains_any(
            &[self.title.as_str(), self.calendar_name.as_str()],
            &[
                "out of office",
                "ooo",
                "vacation",
                "holiday leave",
                "ferias",
                "ausente",
            ],
        )
    }

    #[cfg(test)]
    fn is_focus_time(&self) -> bool {
        contains_any(
            &[self.title.as_str()],
            &["focus", "deep work", "foco", "concentration"],
        )
    }

    #[cfg(test)]
    fn is_travel(&self) -> bool {
        contains_any(
            &[
                self.title.as_str(),
                self.location.as_deref().unwrap_or_default(),
                self.calendar_name.as_str(),
            ],
            &[
                "flight",
                "voo",
                "airport",
                "aeroporto",
                "boarding",
                "embarque",
                "hotel",
                "travel",
                "trip",
                "viagem",
                "train",
                "trem",
                "bus",
                "onibus",
                "reservation",
                "reserva",
            ],
        )
    }

    fn dedupe_key(&self) -> String {
        let end_timestamp = self.end.map(|end| end.timestamp()).unwrap_or_default();
        let identity = self.event_id.as_deref().filter(|id| !id.is_empty());

        if let Some(event_id) = identity {
            return format!(
                "event:{}|{}|{}",
                normalize_text(event_id),
                self.start.timestamp(),
                end_timestamp
            );
        }

        format!(
            "fallback:{}|{}|{}|{}",
            normalize_text(&self.title),
            self.start.timestamp(),
            end_timestamp,
            normalize_text(&self.calendar_id)
        )
    }

    fn rank_for_dedupe(&self) -> (u8, u8, u8) {
        (
            u8::from(self.status.as_deref() == Some("confirmed")),
            u8::from(self.has_meet || self.location.is_some()),
            u8::from(!self.title.trim().is_empty()),
        )
    }
}

pub fn dedupe_events(events: Vec<CalendarEvent>) -> Vec<CalendarEvent> {
    let mut by_key: HashMap<String, CalendarEvent> = HashMap::new();

    for event in events {
        let key = event.dedupe_key();
        match by_key.get_mut(&key) {
            Some(existing) if event.rank_for_dedupe() > existing.rank_for_dedupe() => {
                *existing = event;
            }
            Some(_) => {}
            None => {
                by_key.insert(key, event);
            }
        }
    }

    let mut events = by_key.into_values().collect::<Vec<_>>();
    events.sort_by(sort_events);
    events
}

pub fn sort_events(a: &CalendarEvent, b: &CalendarEvent) -> Ordering {
    (
        a.start.date_naive(),
        !a.all_day,
        a.start.time(),
        normalize_text(&a.title),
    )
        .cmp(&(
            b.start.date_naive(),
            !b.all_day,
            b.start.time(),
            normalize_text(&b.title),
        ))
}

fn normalize_text(value: &str) -> String {
    sanitize_display_text(value).to_lowercase()
}

#[cfg(test)]
fn contains_any(values: &[&str], terms: &[&str]) -> bool {
    values.iter().any(|value| {
        let normalized = normalize_text(value);
        terms.iter().any(|term| normalized.contains(term))
    })
}

fn collapse_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn sanitize_display_text(value: &str) -> String {
    collapse_whitespace(&strip_terminal_controls(value))
}

pub(crate) fn sanitize_imported_title(value: &str) -> String {
    let title = sanitize_display_text(value);
    if title.is_empty() {
        "(untitled)".to_string()
    } else {
        title
    }
}

fn strip_terminal_controls(value: &str) -> String {
    let mut chars = value.chars().peekable();
    let mut out = String::with_capacity(value.len());

    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            strip_escape_sequence(&mut chars);
        } else if is_bidi_control(ch) {
            continue;
        } else if ch.is_control() {
            if ch.is_whitespace() {
                out.push(' ');
            }
        } else {
            out.push(ch);
        }
    }

    out
}

fn strip_escape_sequence<I>(chars: &mut Peekable<I>)
where
    I: Iterator<Item = char>,
{
    match chars.peek().copied() {
        Some('[') => {
            chars.next();
            for ch in chars.by_ref() {
                if ('@'..='~').contains(&ch) {
                    break;
                }
            }
        }
        Some(']') | Some('P') | Some('_') | Some('^') | Some('X') => {
            chars.next();
            strip_until_string_terminator(chars);
        }
        Some(_) => {
            chars.next();
        }
        None => {}
    }
}

fn strip_until_string_terminator<I>(chars: &mut Peekable<I>)
where
    I: Iterator<Item = char>,
{
    let mut saw_escape = false;

    for ch in chars.by_ref() {
        if ch == '\u{7}' {
            break;
        }
        if saw_escape && ch == '\\' {
            break;
        }
        saw_escape = ch == '\u{1b}';
    }
}

fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
    )
}

#[cfg(test)]
pub(crate) fn test_event(title: &str, start: DateTime<Local>) -> CalendarEvent {
    CalendarEvent::new_imported(ImportedEvent {
        title,
        start,
        end: Some(start + Duration::hours(1)),
        all_day: false,
        calendar_name: "Work",
        source: "Calendar",
        location: None,
        calendar_id: "calendar-id",
        event_id: None,
        status: Some("confirmed"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{LocalResult, TimeZone};

    fn local_datetime(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Local> {
        match Local.with_ymd_and_hms(year, month, day, hour, minute, 0) {
            LocalResult::Single(datetime) => datetime,
            LocalResult::Ambiguous(earliest, _) => earliest,
            LocalResult::None => Local
                .with_ymd_and_hms(year, month, day, hour + 1, minute, 0)
                .earliest()
                .expect("valid local datetime"),
        }
    }

    #[test]
    fn sanitize_display_text_strips_terminal_controls_and_bidi_marks() {
        let value = "Title\x1b[31m red\x1b[0m \x1b]52;c;secret\x07\u{202e}\nnext";

        assert_eq!(sanitize_display_text(value), "Title red next");
    }

    #[test]
    fn dedupe_prefers_confirmed_events_with_details() {
        let start = local_datetime(2026, 6, 7, 9, 0);
        let mut lower_ranked = test_event("Team Sync", start);
        lower_ranked.event_id = Some("uid-1".to_string());
        lower_ranked.status = Some("tentative".to_string());

        let mut higher_ranked = test_event("Team Sync", start);
        higher_ranked.event_id = Some("uid-1".to_string());
        higher_ranked.has_meet = true;
        higher_ranked.location = Some("Room A".to_string());

        let deduped = dedupe_events(vec![lower_ranked, higher_ranked]);

        assert_eq!(deduped.len(), 1);
        assert!(deduped[0].has_meet);
        assert_eq!(deduped[0].location.as_deref(), Some("Room A"));
    }

    #[test]
    fn all_day_holiday_is_categorized_without_google_metadata() {
        let start = local_datetime(2026, 12, 25, 0, 0);
        let mut event = test_event("Christmas Day", start);
        event.all_day = true;

        assert_eq!(event.category(), EventCategory::Holiday);
    }
}
