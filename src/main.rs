mod calendar;
mod display;
mod eventkit;
mod ics;
mod ui;

use anyhow::{Context, Result};
use calendar::CalendarEvent;
use chrono::{Local, NaiveDate};
use clap::Parser;
use display::{
    Theme, colorize_day_label, colorize_details, colorize_time_label, colorize_title, day_label,
    format_duration, stdout_colors_enabled, time_label,
};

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
    about = "A quiet, read-only terminal agenda for macOS Calendar",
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

    /// Show extra columns like duration, video indicator, source, and calendar name.
    #[arg(long)]
    details: bool,

    /// Use the interactive screen-fitting TUI with the `more` command.
    #[arg(long)]
    tui: bool,

    /// Disable ANSI colors in plain stdout output. Also disabled by NO_COLOR.
    #[arg(long)]
    no_color: bool,

    /// Color theme for stdout ANSI and TUI rendering. Falls back to TCLOCK_WIDGET_THEME, then default.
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

    if cli.tui {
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
        return ui::run(
            events,
            cli.details,
            theme.palette(),
            fetched_at.date_naive(),
            (fetched_at + chrono::Duration::days(fetch_days)).date_naive(),
            &mut refresh,
        );
    }

    print_events(
        &events,
        cli.details,
        stdout_colors_enabled(cli.no_color),
        theme.palette(),
    );
    Ok(())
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

fn print_events(
    events: &[CalendarEvent],
    show_details: bool,
    use_color: bool,
    palette: display::Palette,
) {
    if events.is_empty() {
        println!("No upcoming appointments.");
        return;
    }

    let today = Local::now().date_naive();
    let mut current_day = None::<NaiveDate>;

    for event in events {
        let event_day = event.start_date();
        if current_day != Some(event_day) {
            if current_day.is_some() {
                println!();
            }
            let label = day_label(event_day, today);
            println!(
                "{}",
                colorize_day_label(&label, event_day, today, use_color, palette)
            );
            current_day = Some(event_day);
        }

        println!("{}", event_line(event, show_details, use_color, palette));
    }
}

fn event_line(
    event: &CalendarEvent,
    show_details: bool,
    use_color: bool,
    palette: display::Palette,
) -> String {
    let category = event.category();
    let time = format!("{:<7}", time_label(event));
    let time = colorize_time_label(&time, category, use_color, palette);
    let title = colorize_title(&event.title, category, use_color, palette);

    if show_details {
        let details = colorize_details(&details(event), use_color, palette);
        format!("  {time}  {title}  {details}")
    } else {
        format!("  {time}  {title}")
    }
}

fn details(event: &CalendarEvent) -> String {
    let mut parts = Vec::new();

    if let Some(minutes) = event.duration_minutes() {
        parts.push(format_duration(minutes));
    }
    if event.has_meet {
        parts.push("Video".to_string());
    }
    parts.push(format!("{} · {}", event.source, event.calendar_name));
    if let Some(location) = event
        .location
        .as_deref()
        .filter(|location| !location.is_empty())
    {
        parts.push(location.to_string());
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Local, LocalResult, TimeZone};
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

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
    fn event_line_stays_plain_when_color_is_disabled() {
        let mut event = calendar::test_event("Some holiday", local_datetime(2026, 12, 25, 9, 0));
        event.all_day = true;

        assert_eq!(
            event_line(&event, false, false, Theme::Default.palette()),
            "  all-day  Some holiday"
        );
    }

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
