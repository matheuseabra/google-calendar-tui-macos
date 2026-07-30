mod calendar;
mod display;
mod eventkit;
mod ics;
mod ui;

use anyhow::{Context, Result};
use calendar::CalendarEvent;
use chrono::Local;
use clap::Parser;
use display::Theme;

const DEFAULT_FETCH_DAYS: i64 = 60;
const WIDGET_THEME_ENV: &str = "TCLOCK_WIDGET_THEME";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EventSource {
    EventKit,
    Ics,
}

#[derive(Debug, Parser)]
#[command(
    name = "macos-calendar-tui",
    about = "A read-only terminal week calendar for macOS Calendar",
    version
)]
struct Cli {
    /// Calendar filter. Repeat or comma-separate; matches calendar ID, name, or source.
    #[arg(short, long, value_delimiter = ',')]
    calendar: Vec<String>,

    /// List usable macOS Calendar calendars and exit.
    #[arg(long)]
    list_calendars: bool,

    /// Fetch events from a private ICS/iCal URL instead of macOS Calendar. Repeat for multiple calendars.
    #[arg(long, value_name = "URL", conflicts_with_all = ["list_calendars", "calendar"])]
    ics: Vec<String>,

    /// Show event time and title inside sufficiently large event cards.
    #[arg(long)]
    details: bool,

    /// Color theme for calendar rendering. Falls back to TCLOCK_WIDGET_THEME, then default.
    #[arg(long, value_enum, value_name = "THEME")]
    theme: Option<Theme>,

    /// Number of future days to fetch once at startup.
    #[arg(long, default_value_t = DEFAULT_FETCH_DAYS, value_name = "DAYS")]
    fetch_days: i64,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let calendar_filters = cli
        .calendar
        .iter()
        .map(|calendar| calendar.trim())
        .filter(|calendar| !calendar.is_empty())
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();

    if cli.list_calendars {
        let calendars = eventkit::list_calendars(&calendar_filters)
            .await
            .context("calendar listing failed")?;
        if calendars.is_empty() {
            println!("No event calendars are available in macOS Calendar.");
        } else {
            for calendar in calendars {
                println!("{}\t{}\t{}", calendar.name, calendar.id, calendar.source);
            }
        }
        return Ok(());
    }

    let fetched_at = Local::now();
    let fetch_days = cli.fetch_days.max(1);
    let source = event_source(&cli);
    let events = fetch_normalized_events(
        source,
        &calendar_filters,
        &cli.ics,
        fetch_days,
        fetched_at,
        false,
    )
    .await?;

    let theme = resolve_theme(cli.theme);

    let calendar_filters = calendar_filters.clone();
    let ics_urls = cli.ics.clone();
    let mut refresh = move || {
        let refreshed_at = Local::now();
        let events = tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(fetch_normalized_events(
                source,
                &calendar_filters,
                &ics_urls,
                fetch_days,
                refreshed_at,
                true,
            ))
        })?;
        Ok(ui::RefreshResult {
            events,
            range_start: refreshed_at.date_naive(),
            range_end: (refreshed_at + chrono::Duration::days(fetch_days)).date_naive(),
        })
    };
    ui::run(
        events,
        cli.details,
        theme.palette(),
        fetched_at.date_naive(),
        (fetched_at + chrono::Duration::days(fetch_days)).date_naive(),
        &mut refresh,
    )
}

async fn fetch_normalized_events(
    source: EventSource,
    calendar_filters: &[String],
    ics_urls: &[String],
    fetch_days: i64,
    fetched_at: chrono::DateTime<Local>,
    refresh_sources: bool,
) -> Result<Vec<CalendarEvent>> {
    let events = match source {
        EventSource::EventKit => {
            eventkit::fetch_events(calendar_filters, fetch_days, refresh_sources)
                .await
                .context("calendar fetch failed")?
        }
        EventSource::Ics => ics::fetch_sources(ics_urls, fetch_days)
            .await
            .context("ICS fetch failed")?,
    };

    let mut events = calendar::dedupe_events(events);
    events.retain(|event| !event.is_past(fetched_at));
    Ok(events)
}

fn event_source(cli: &Cli) -> EventSource {
    if cli.ics.is_empty() {
        EventSource::EventKit
    } else {
        EventSource::Ics
    }
}

fn resolve_theme(cli_theme: Option<Theme>) -> Theme {
    cli_theme
        .or_else(|| {
            std::env::var(WIDGET_THEME_ENV)
                .ok()
                .and_then(|theme| Theme::parse_name(&theme))
        })
        .unwrap_or(Theme::Default)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn theme_falls_back_to_tclock_widget_theme_env() {
        let _guard = ENV_LOCK.lock().expect("env lock");
        let previous = std::env::var_os(WIDGET_THEME_ENV);

        unsafe { std::env::set_var(WIDGET_THEME_ENV, "nerv") };
        assert_eq!(resolve_theme(None), Theme::Nerv);
        assert_eq!(resolve_theme(Some(Theme::Evangelion)), Theme::Evangelion);

        unsafe {
            if let Some(previous) = previous {
                std::env::set_var(WIDGET_THEME_ENV, previous);
            } else {
                std::env::remove_var(WIDGET_THEME_ENV);
            }
        }
    }

    #[test]
    fn cli_rejects_ics_with_eventkit_options() {
        assert!(
            Cli::try_parse_from([
                "app",
                "--ics",
                "https://example.invalid/a.ics",
                "--list-calendars"
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "app",
                "--ics",
                "https://example.invalid/a.ics",
                "--calendar",
                "work"
            ])
            .is_err()
        );
    }

    #[test]
    fn ics_arguments_select_the_ics_source() {
        let cli = Cli::try_parse_from(["app", "--ics", "https://example.invalid/a.ics"])
            .expect("valid ICS invocation");

        assert_eq!(event_source(&cli), EventSource::Ics);
    }
}
