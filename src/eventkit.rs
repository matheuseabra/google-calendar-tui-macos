use std::{
    collections::{HashMap, HashSet},
    sync::mpsc,
    time::Duration as StdDuration,
};

use anyhow::{Context, Result, bail};
use block2::RcBlock;
use chrono::{DateTime, Duration, Local, Utc};
use objc2::{AnyThread, runtime::Bool};
use objc2_event_kit::{EKAuthorizationStatus, EKCalendar, EKEntityType, EKEventStore};
use objc2_foundation::{NSArray, NSDate, NSError};

use crate::calendar::{CalendarEvent, ImportedEvent, sanitize_display_text};

const AUTHORIZATION_TIMEOUT_SECS: u64 = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarRef {
    pub id: String,
    pub name: String,
    pub source: String,
}

pub async fn list_calendars(filters: &[String]) -> Result<Vec<CalendarRef>> {
    let store = new_store();
    ensure_calendar_access(&store).await?;
    let calendars = calendars_from_store(&store);
    select_calendars(calendars, filters)
}

pub async fn fetch_events(
    filters: &[String],
    fetch_days: i64,
    refresh_sources: bool,
) -> Result<Vec<CalendarEvent>> {
    let store = new_store();
    ensure_calendar_access(&store).await?;
    if refresh_sources {
        // EventKit otherwise may serve the same local cache after the user requests `r`.
        unsafe { store.refreshSourcesIfNecessary() };
    }

    let calendars = calendars_from_store(&store);
    let selected = select_calendars(calendars, filters)?;
    let metadata = selected
        .into_iter()
        .map(|calendar| (calendar.id.clone(), calendar))
        .collect::<HashMap<_, _>>();
    let selected_ids = metadata.keys().cloned().collect::<HashSet<_>>();

    let now = Local::now();
    let end = now + Duration::days(fetch_days.max(1));
    let start_date = nsdate(now);
    let end_date = nsdate(end);
    let predicate = unsafe {
        store.predicateForEventsWithStartDate_endDate_calendars(&start_date, &end_date, None)
    };
    let events = unsafe { store.eventsMatchingPredicate(&predicate) };

    Ok(events
        .iter()
        .filter_map(|event| {
            let calendar = unsafe { event.calendar() }?;
            let calendar_id = unsafe { calendar.calendarIdentifier() }.to_string();
            let calendar = metadata.get(&calendar_id)?;
            selected_ids
                .contains(&calendar_id)
                .then(|| convert_event(&event, calendar))
        })
        .collect())
}

fn new_store() -> objc2::rc::Retained<EKEventStore> {
    unsafe { EKEventStore::init(EKEventStore::alloc()) }
}

async fn ensure_calendar_access(store: &EKEventStore) -> Result<()> {
    let status = unsafe { EKEventStore::authorizationStatusForEntityType(EKEntityType::Event) };
    if status == EKAuthorizationStatus::FullAccess {
        return Ok(());
    }

    if status == EKAuthorizationStatus::NotDetermined {
        let (sender, receiver) = mpsc::sync_channel(1);
        let completion: RcBlock<dyn Fn(Bool, *mut NSError)> =
            RcBlock::new(move |granted: Bool, _error: *mut NSError| {
                let _ = sender.send(bool::from(granted));
            });
        unsafe {
            store.requestFullAccessToEventsWithCompletion(&*completion as *const _ as *mut _);
        }
        let granted = receiver
            .recv_timeout(StdDuration::from_secs(AUTHORIZATION_TIMEOUT_SECS))
            .context("Calendar permission request did not complete")?;
        if granted
            && unsafe { EKEventStore::authorizationStatusForEntityType(EKEntityType::Event) }
                == EKAuthorizationStatus::FullAccess
        {
            return Ok(());
        }
    }

    bail!(
        "Calendar access is required. Grant access in System Settings > Privacy & Security > Calendars, then run macos-calendar-tui again."
    )
}

fn calendars_from_store(store: &EKEventStore) -> Vec<CalendarRef> {
    let calendars: objc2::rc::Retained<NSArray<EKCalendar>> =
        unsafe { store.calendarsForEntityType(EKEntityType::Event) };
    let mut out = calendars
        .iter()
        .map(|calendar| CalendarRef {
            id: unsafe { calendar.calendarIdentifier() }.to_string(),
            name: sanitized_or(unsafe { calendar.title() }.to_string(), "Calendar"),
            source: unsafe { calendar.source() }
                .map(|source| sanitized_or(unsafe { source.title() }.to_string(), "Calendar"))
                .unwrap_or_else(|| "Calendar".to_string()),
        })
        .collect::<Vec<_>>();
    out.sort_by_key(|calendar| (calendar.source.to_lowercase(), calendar.name.to_lowercase()));
    out
}

pub fn select_calendars(
    calendars: Vec<CalendarRef>,
    filters: &[String],
) -> Result<Vec<CalendarRef>> {
    let filters = filters
        .iter()
        .map(|filter| filter.trim())
        .filter(|filter| !filter.is_empty())
        .collect::<Vec<_>>();
    if filters.is_empty() {
        return Ok(calendars);
    }

    let mut selected = HashMap::new();
    for filter in filters {
        let exact = calendars
            .iter()
            .filter(|calendar| {
                calendar.id.eq_ignore_ascii_case(filter)
                    || calendar.name.eq_ignore_ascii_case(filter)
            })
            .cloned()
            .collect::<Vec<_>>();
        let matching = if exact.is_empty() {
            let filter = filter.to_lowercase();
            calendars
                .iter()
                .filter(|calendar| {
                    calendar.id.to_lowercase().contains(&filter)
                        || calendar.name.to_lowercase().contains(&filter)
                        || calendar.source.to_lowercase().contains(&filter)
                })
                .cloned()
                .collect()
        } else {
            exact
        };

        match matching.as_slice() {
            [] => bail!(
                "No calendar matched '{filter}'. Available: {}",
                calendar_labels(&calendars)
            ),
            [calendar] => {
                selected.insert(calendar.id.clone(), calendar.clone());
            }
            _ => bail!(
                "Calendar filter '{filter}' matched multiple calendars: {}. Use an exact calendar identifier or title.",
                matching
                    .iter()
                    .map(CalendarRef::label)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }

    let mut selected = selected.into_values().collect::<Vec<_>>();
    selected.sort_by_key(|calendar| (calendar.source.to_lowercase(), calendar.name.to_lowercase()));
    Ok(selected)
}

impl CalendarRef {
    fn label(&self) -> String {
        format!("{} ({})", self.name, self.source)
    }
}

fn calendar_labels(calendars: &[CalendarRef]) -> String {
    if calendars.is_empty() {
        "none".to_string()
    } else {
        calendars
            .iter()
            .map(CalendarRef::label)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn convert_event(event: &objc2_event_kit::EKEvent, calendar: &CalendarRef) -> CalendarEvent {
    let title = unsafe { event.title() }.to_string();
    let location = unsafe { event.location() }.map(|value| value.to_string());
    let notes = unsafe { event.notes() }.map(|value| value.to_string());
    let url = unsafe { event.URL() }
        .and_then(|value| value.absoluteString().map(|value| value.to_string()));
    let status = format!("{:?}", unsafe { event.status() }).to_ascii_lowercase();
    let event_id = unsafe { event.eventIdentifier() }.map(|value| value.to_string());

    convert_event_data(
        EventData {
            title: &title,
            start: local_date(unsafe { event.startDate() }),
            end: Some(local_date(unsafe { event.endDate() })),
            all_day: unsafe { event.isAllDay() },
            location: location.as_deref(),
            notes: notes.as_deref(),
            url: url.as_deref(),
            event_id: event_id.as_deref(),
            status: &status,
        },
        calendar,
    )
}

struct EventData<'a> {
    title: &'a str,
    start: DateTime<Local>,
    end: Option<DateTime<Local>>,
    all_day: bool,
    location: Option<&'a str>,
    notes: Option<&'a str>,
    url: Option<&'a str>,
    event_id: Option<&'a str>,
    status: &'a str,
}

fn convert_event_data(data: EventData<'_>, calendar: &CalendarRef) -> CalendarEvent {
    let mut converted = CalendarEvent::new_imported(ImportedEvent {
        title: data.title,
        start: data.start,
        end: data.end,
        all_day: data.all_day,
        calendar_name: &calendar.name,
        source: &calendar.source,
        location: data.location,
        calendar_id: &calendar.id,
        event_id: data.event_id,
        status: Some(data.status),
    });
    converted.has_meet = contains_meeting_link(data.url)
        || contains_meeting_link(data.location)
        || contains_meeting_link(data.notes);
    converted
}

fn nsdate(value: DateTime<Local>) -> objc2::rc::Retained<NSDate> {
    NSDate::dateWithTimeIntervalSince1970(value.timestamp_millis() as f64 / 1_000.0)
}

fn local_date(value: objc2::rc::Retained<NSDate>) -> DateTime<Local> {
    let seconds = value.timeIntervalSince1970();
    let seconds = seconds.floor() as i64;
    let nanos = ((value.timeIntervalSince1970() - seconds as f64) * 1_000_000_000.0) as u32;
    DateTime::<Utc>::from_timestamp(seconds, nanos)
        .expect("EventKit returns a valid NSDate")
        .with_timezone(&Local)
}

fn sanitized_or(value: String, fallback: &str) -> String {
    let value = sanitize_display_text(&value);
    if value.is_empty() {
        fallback.to_string()
    } else {
        value
    }
}

fn contains_meeting_link(value: Option<&str>) -> bool {
    value.is_some_and(|value| {
        let value = value.to_ascii_lowercase();
        value.contains("meet.google.com")
            || value.contains("zoom.us")
            || value.contains("teams.microsoft.com")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{LocalResult, TimeZone};

    fn calendar(id: &str, name: &str, source: &str) -> CalendarRef {
        CalendarRef {
            id: id.to_string(),
            name: name.to_string(),
            source: source.to_string(),
        }
    }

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
    fn selects_exact_calendar_before_source_substring() {
        let calendars = vec![
            calendar("one", "Work", "Google"),
            calendar("two", "Work Trips", "Google"),
        ];
        let selected = select_calendars(calendars, &["Work".to_string()]).expect("exact selection");
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].id, "one");
    }

    #[test]
    fn rejects_ambiguous_calendar_filter() {
        let calendars = vec![
            calendar("one", "Work", "Google"),
            calendar("two", "Personal", "Google"),
        ];
        assert!(select_calendars(calendars, &["google".to_string()]).is_err());
    }

    #[test]
    fn selects_a_unique_case_insensitive_source_substring() {
        let calendars = vec![
            calendar("one", "Work", "Google Workspace"),
            calendar("two", "Personal", "iCloud"),
        ];

        let selected =
            select_calendars(calendars, &["workspace".to_string()]).expect("unique source match");

        assert_eq!(selected[0].id, "one");
    }

    #[test]
    fn converts_event_data_without_requiring_eventkit_objects() {
        let start = local_datetime(2026, 7, 12, 9, 0);
        let event = convert_event_data(
            EventData {
                title: "Planning\x1b[31m session\x1b[0m",
                start,
                end: Some(start + Duration::minutes(45)),
                all_day: false,
                location: Some("Room A\nhttps://zoom.us/j/123"),
                notes: Some("agenda"),
                url: None,
                event_id: Some("event-123"),
                status: "confirmed",
            },
            &calendar("calendar-123", "Work", "Google Workspace"),
        );

        assert_eq!(event.title, "Planning session");
        assert_eq!(
            event.location.as_deref(),
            Some("Room A https://zoom.us/j/123")
        );
        assert_eq!(event.duration_minutes(), Some(45));
        assert!(event.has_meet);
        assert_eq!(event.calendar_id, "calendar-123");
    }
}
