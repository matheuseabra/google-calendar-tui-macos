use std::{collections::HashMap, io, time::Duration as StdDuration};

use anyhow::Result;
use chrono::{Datelike, Duration, Local, NaiveDate, Timelike};
use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event as CrosstermEvent, KeyCode,
        KeyEventKind, MouseButton, MouseEventKind,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    calendar::{CalendarEvent, EventCategory, sanitize_display_text},
    display::{Palette, RgbColor, compact_day_label, day_label, format_duration, time_label},
};

const EVENT_POLL_INTERVAL_MS: u64 = 250;
const MIN_BODY_WIDTH: usize = 10;
const MIN_BODY_ROWS: usize = 2;
const COMPACT_EVENT_WIDTH: usize = 18;
const CATEGORY_MARKER_MIN_WIDTH: usize = 20;
const META_MIN_TITLE_GAP: usize = 12;
const SOURCE_META_MIN_WIDTH: usize = 60;
const LOCATION_META_MIN_WIDTH: usize = 96;
const FOOTER_TINY_WIDTH: usize = 20;
const FOOTER_COMPACT_WIDTH: usize = 36;
const WEEK_MIN_WIDTH: u16 = 94;
const WEEK_MIN_HEIGHT: u16 = 22;
const WEEK_SIDEBAR_MIN_WIDTH: u16 = 118;
const WEEK_SIDEBAR_WIDTH: u16 = 24;
const TIME_GUTTER_WIDTH: u16 = 7;
const TIME_SCROLL_STEP_MINUTES: i64 = 60;
const WEEK_VISIBLE_MINUTES_PER_ROW: i64 = 60;
const EVENT_CARD_SEPARATOR_ROWS: u16 = 1;

#[derive(Debug)]
struct App {
    events: Vec<CalendarEvent>,
    show_details: bool,
    start_index: usize,
    period_end_index: Option<usize>,
    last_plan: PlanSummary,
    palette: Palette,
    week_start: NaiveDate,
    time_scroll_minutes: i64,
    selected_event: Option<usize>,
    focus: WeekFocus,
    show_selected_details: bool,
    show_settings: bool,
    show_help: bool,
    notification: Option<String>,
    range_start: NaiveDate,
    range_end: NaiveDate,
    month_start: NaiveDate,
    selected_day: NaiveDate,
    event_hitboxes: Vec<EventHitbox>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WeekFocus {
    Header,
    Sidebar,
    Grid,
}

#[derive(Debug, Clone, Copy)]
struct EventHitbox {
    area: Rect,
    event_index: usize,
}

pub(crate) struct RefreshResult {
    pub(crate) events: Vec<CalendarEvent>,
    pub(crate) range_start: NaiveDate,
    pub(crate) range_end: NaiveDate,
}

impl App {
    fn new(
        events: Vec<CalendarEvent>,
        show_details: bool,
        palette: Palette,
        range_start: NaiveDate,
        range_end: NaiveDate,
    ) -> Self {
        let today = Local::now().date_naive().clamp(range_start, range_end);
        let selected_event = events
            .iter()
            .position(|event| week_start(event.start_date()) == week_start(today));
        Self {
            events,
            show_details,
            start_index: 0,
            period_end_index: None,
            last_plan: PlanSummary::default(),
            palette,
            week_start: week_start(today),
            time_scroll_minutes: 8 * 60,
            selected_event,
            focus: WeekFocus::Grid,
            show_selected_details: false,
            show_settings: false,
            show_help: false,
            notification: None,
            range_start,
            range_end,
            month_start: month_start(today),
            selected_day: today,
            event_hitboxes: Vec::new(),
        }
    }

    fn more(&mut self) {
        if self.last_plan.can_more
            && let Some(index) = self.last_plan.first_hidden
        {
            self.start_index = index.min(self.events.len());
            self.period_end_index = self.last_plan.more_end_index;
        }
    }

    fn top(&mut self) {
        self.start_index = 0;
        self.period_end_index = None;
    }

    fn move_week(&mut self, direction: i64) {
        self.move_day(direction * 7);
    }

    fn go_to_today(&mut self) {
        let today = Local::now().date_naive();
        if today < self.range_start || today > self.range_end {
            self.notification = Some("Today is outside fetched range".to_string());
            return;
        }

        self.set_selected_day(today);
        self.notification = None;
    }

    fn scroll_time(&mut self, direction: i64, rows: u16) {
        let increment = TIME_SCROLL_STEP_MINUTES * direction * i64::from(rows.max(1));
        self.time_scroll_minutes = (self.time_scroll_minutes + increment).clamp(0, 23 * 60);
    }

    fn cycle_focus(&mut self, reverse: bool) {
        self.focus = match (self.focus, reverse) {
            (WeekFocus::Header, false) | (WeekFocus::Grid, true) => WeekFocus::Sidebar,
            (WeekFocus::Sidebar, false) | (WeekFocus::Header, true) => WeekFocus::Grid,
            (WeekFocus::Grid, false) | (WeekFocus::Sidebar, true) => WeekFocus::Header,
        };
    }

    fn select_next_event(&mut self) {
        self.select_event_by_offset(1);
    }

    fn select_previous_event(&mut self) {
        self.select_event_by_offset(-1);
    }

    fn select_event_by_offset(&mut self, offset: isize) {
        let visible = self.visible_event_indices();
        if visible.is_empty() {
            self.selected_event = None;
            return;
        }

        let selected = self
            .selected_event
            .and_then(|selected| visible.iter().position(|index| *index == selected))
            .map(|position| {
                (position as isize + offset).rem_euclid(visible.len() as isize) as usize
            })
            .unwrap_or_else(|| {
                if offset.is_negative() {
                    visible.len() - 1
                } else {
                    0
                }
            });
        // Tab changes the card selection without moving the independent month cursor.
        self.selected_event = Some(visible[selected]);
    }

    fn select_event(&mut self, index: usize) {
        self.selected_event = Some(index);
        if let Some(event) = self.events.get(index) {
            self.selected_day = event.start_date();
            self.month_start = month_start(self.selected_day);
        }
    }

    fn visible_event_indices(&self) -> Vec<usize> {
        self.events
            .iter()
            .enumerate()
            .filter_map(|(index, event)| event_is_in_week(event, self.week_start).then_some(index))
            .collect()
    }

    fn select_event_at(&mut self, column: u16, row: u16) -> bool {
        let selected = self.event_hitboxes.iter().rev().find_map(|hitbox| {
            (column >= hitbox.area.x
                && column < hitbox.area.right()
                && row >= hitbox.area.y
                && row < hitbox.area.bottom())
            .then_some(hitbox.event_index)
        });
        if let Some(index) = selected {
            self.select_event(index);
            self.show_selected_details = true;
            return true;
        }
        false
    }

    fn reveal_selected_event(&mut self) {
        let Some(event) = self.selected_event.and_then(|index| self.events.get(index)) else {
            return;
        };
        self.time_scroll_minutes =
            (minute_of_day(event.start) - 2 * TIME_SCROLL_STEP_MINUTES).max(0);
        self.show_selected_details = !self.show_selected_details;
    }

    fn move_month(&mut self, direction: i32) {
        let next_month = shift_month(self.month_start, direction);
        let next_day = next_month.max(self.range_start).min(self.range_end);
        if next_day != next_month {
            self.notification = Some("Outside fetched range".to_string());
            return;
        }
        self.set_selected_day(next_day);
        self.notification = None;
    }

    fn move_day(&mut self, direction: i64) {
        let next = self.selected_day + Duration::days(direction);
        if next < self.range_start || next > self.range_end {
            self.notification = Some("Outside fetched range".to_string());
            return;
        }
        self.set_selected_day(next);
        self.notification = None;
    }

    fn set_selected_day(&mut self, day: NaiveDate) {
        self.selected_day = day;
        self.week_start = week_start(day);
        self.month_start = month_start(day);
        self.selected_event = self
            .events
            .iter()
            .position(|event| event.start_date() == day);
    }

    fn replace_events(
        &mut self,
        events: Vec<CalendarEvent>,
        range_start: NaiveDate,
        range_end: NaiveDate,
    ) {
        self.events = events;
        self.range_start = range_start;
        self.range_end = range_end;
        self.selected_day = self.selected_day.clamp(self.range_start, self.range_end);
        self.week_start = week_start(self.selected_day);
        self.month_start = month_start(self.selected_day);
        self.selected_event = self
            .events
            .iter()
            .position(|event| event.start_date() == self.selected_day);
    }
}

#[derive(Debug, Clone, Default)]
struct PlanSummary {
    first_hidden: Option<usize>,
    last_visible: Option<usize>,
    can_more: bool,
    more_hidden_count: usize,
    more_label: Option<String>,
    more_end_index: Option<usize>,
}

pub fn run(
    events: Vec<CalendarEvent>,
    show_details: bool,
    palette: Palette,
    range_start: NaiveDate,
    range_end: NaiveDate,
    refresh: &mut dyn FnMut() -> Result<RefreshResult>,
) -> Result<()> {
    enable_raw_mode()?;
    let mut guard = TerminalGuard {
        alternate_screen: false,
    };
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    guard.alternate_screen = true;

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let mut app = App::new(events, show_details, palette, range_start, range_end);
    let result = run_loop(&mut terminal, &mut app, refresh);

    let _ = terminal.show_cursor();

    result
}

struct TerminalGuard {
    alternate_screen: bool,
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        if self.alternate_screen {
            let mut stdout = io::stdout();
            let _ = execute!(stdout, DisableMouseCapture, LeaveAlternateScreen);
        }
    }
}

fn run_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
    refresh: &mut dyn FnMut() -> Result<RefreshResult>,
) -> Result<()> {
    loop {
        terminal.draw(|frame| render(frame, app))?;

        if !event::poll(StdDuration::from_millis(EVENT_POLL_INTERVAL_MS))? {
            continue;
        }

        match event::read()? {
            CrosstermEvent::Key(key) if key.kind == KeyEventKind::Press => {
                if matches!(key.code, KeyCode::Char('q')) {
                    break;
                }

                if matches!(key.code, KeyCode::Esc) {
                    if app.show_help {
                        app.show_help = false;
                    } else if app.show_settings {
                        app.show_settings = false;
                    } else if app.show_selected_details {
                        app.show_selected_details = false;
                    } else {
                        app.notification = Some("Press q to quit".to_string());
                    }
                    continue;
                }

                if matches!(key.code, KeyCode::Char('s')) {
                    app.show_settings = !app.show_settings;
                    app.show_help = false;
                    continue;
                }
                if matches!(key.code, KeyCode::Char('?')) {
                    app.show_help = !app.show_help;
                    app.show_settings = false;
                    continue;
                }
                if matches!(key.code, KeyCode::Char('r')) {
                    app.notification = Some("Refreshing calendar data...".to_string());
                    terminal.draw(|frame| render(frame, app))?;
                    match refresh() {
                        Ok(refreshed) => {
                            let count = refreshed.events.len();
                            app.replace_events(
                                refreshed.events,
                                refreshed.range_start,
                                refreshed.range_end,
                            );
                            app.notification =
                                Some(format!("Calendar refreshed: {count} event(s)"));
                        }
                        Err(error) => {
                            app.notification = Some(format!(
                                "Refresh failed: {}",
                                sanitize_display_text(&error.to_string())
                            ));
                        }
                    }
                    continue;
                }
                if app.show_settings || app.show_help {
                    if matches!(key.code, KeyCode::Char('d')) {
                        app.show_details = !app.show_details;
                        app.notification = Some(if app.show_details {
                            "Event details enabled".to_string()
                        } else {
                            "Event details hidden".to_string()
                        });
                    }
                    continue;
                }

                if app_week_mode(terminal.size()?.into()) {
                    if matches!(key.code, KeyCode::Tab) {
                        if key.modifiers.contains(event::KeyModifiers::SHIFT) {
                            app.select_previous_event();
                        } else {
                            app.select_next_event();
                        }
                        continue;
                    }
                    match key.code {
                        KeyCode::Char('[') => app.move_month(-1),
                        KeyCode::Char(']') => app.move_month(1),
                        KeyCode::Char('f') => {
                            app.cycle_focus(false);
                            app.notification = Some(match app.focus {
                                WeekFocus::Header => {
                                    "Header focus: Left/Right changes week".to_string()
                                }
                                WeekFocus::Sidebar => {
                                    "Month focus: arrows move the selected day".to_string()
                                }
                                WeekFocus::Grid => "Grid focus: arrows scroll time".to_string(),
                            });
                        }
                        KeyCode::Enter => app.reveal_selected_event(),
                        KeyCode::Char('t') | KeyCode::Home => app.go_to_today(),
                        key => match app.focus {
                            WeekFocus::Header => match key {
                                KeyCode::Left | KeyCode::Char('h') => app.move_week(-1),
                                KeyCode::Right | KeyCode::Char('l') => app.move_week(1),
                                _ => {}
                            },
                            WeekFocus::Sidebar => match key {
                                KeyCode::Left | KeyCode::Char('h') => app.move_day(-1),
                                KeyCode::Right | KeyCode::Char('l') => app.move_day(1),
                                KeyCode::Up | KeyCode::Char('k') => app.move_day(-7),
                                KeyCode::Down | KeyCode::Char('j') => app.move_day(7),
                                _ => {}
                            },
                            WeekFocus::Grid => match key {
                                KeyCode::Up | KeyCode::Char('k') => app.scroll_time(-1, 1),
                                KeyCode::Down | KeyCode::Char('j') => app.scroll_time(1, 1),
                                KeyCode::PageUp => app.scroll_time(-1, 8),
                                KeyCode::PageDown => app.scroll_time(1, 8),
                                _ => {}
                            },
                        },
                    }
                } else {
                    match key.code {
                        KeyCode::Char('m') | KeyCode::Char(' ') | KeyCode::Down => app.more(),
                        KeyCode::Home | KeyCode::Char('0') => app.top(),
                        _ => {}
                    }
                }
            }
            CrosstermEvent::Mouse(mouse)
                if matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
                    && app_week_mode(terminal.size()?.into())
                    && !app.show_settings
                    && !app.show_help
                    && !app.show_selected_details
                    && app.select_event_at(mouse.column, mouse.row) =>
            {
                app.notification = Some("Selected event: details opened".to_string());
            }
            CrosstermEvent::Resize(_, _) => {}
            _ => {}
        }
    }

    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TimedPlacement {
    event_index: usize,
    day_offset: u8,
    start_minute: i64,
    end_minute: i64,
    lane: usize,
    lane_count: usize,
}

fn app_week_mode(area: Rect) -> bool {
    area.width >= WEEK_MIN_WIDTH && area.height >= WEEK_MIN_HEIGHT
}

fn week_start(date: NaiveDate) -> NaiveDate {
    date - Duration::days(i64::from(date.weekday().num_days_from_sunday()))
}

fn month_start(date: NaiveDate) -> NaiveDate {
    date.with_day(1).expect("every date has a first day")
}

fn shift_month(date: NaiveDate, direction: i32) -> NaiveDate {
    let mut month = month_start(date);
    for _ in 0..direction.unsigned_abs() {
        month = if direction.is_negative() {
            month_start(month.pred_opt().expect("supported date range"))
        } else {
            let mut last = month;
            while last
                .succ_opt()
                .is_some_and(|next| next.month() == month.month())
            {
                last = last.succ_opt().expect("checked successor");
            }
            last.succ_opt().expect("supported date range")
        };
    }
    month
}

#[cfg(test)]
fn fetched_week_bounds(
    events: &[CalendarEvent],
    fallback_week: NaiveDate,
) -> (NaiveDate, NaiveDate) {
    let first = events
        .iter()
        .map(CalendarEvent::start_date)
        .min()
        .map(week_start)
        .unwrap_or(fallback_week);
    let last = events
        .iter()
        .filter_map(|event| {
            event
                .end
                .map(|end| end.date_naive())
                .or(Some(event.start_date()))
        })
        .max()
        .map(week_start)
        .unwrap_or(fallback_week);
    (first, last.max(first))
}

fn event_is_in_week(event: &CalendarEvent, start: NaiveDate) -> bool {
    let end = event
        .end
        .map(|end| end.date_naive())
        .unwrap_or(event.start_date());
    event.start_date() < start + Duration::days(7) && end >= start
}

fn minute_of_day(value: chrono::DateTime<Local>) -> i64 {
    i64::from(value.hour()) * 60 + i64::from(value.minute())
}

fn timed_placements(events: &[CalendarEvent], start: NaiveDate) -> Vec<TimedPlacement> {
    let mut placements = Vec::new();

    for (event_index, event) in events.iter().enumerate() {
        if event.all_day || !event_is_in_week(event, start) {
            continue;
        }

        let end = event.end.unwrap_or(event.start + Duration::hours(1));
        for day_offset in 0..7u8 {
            let day = start + Duration::days(i64::from(day_offset));
            if event.start_date() > day || end.date_naive() < day {
                continue;
            }

            let start_minute = if event.start_date() == day {
                minute_of_day(event.start)
            } else {
                0
            };
            let end_minute = if end.date_naive() == day {
                minute_of_day(end)
            } else {
                24 * 60
            };
            if end_minute <= start_minute {
                continue;
            }

            placements.push(TimedPlacement {
                event_index,
                day_offset,
                start_minute,
                end_minute,
                lane: 0,
                lane_count: 1,
            });
        }
    }

    for day_offset in 0..7u8 {
        let mut indices = placements
            .iter()
            .enumerate()
            .filter_map(|(index, placement)| (placement.day_offset == day_offset).then_some(index))
            .collect::<Vec<_>>();
        indices.sort_by_key(|index| {
            let placement = &placements[*index];
            (
                placement.start_minute,
                placement.end_minute,
                placement.event_index,
            )
        });

        let mut group_start = 0;
        while group_start < indices.len() {
            let mut group_end = placements[indices[group_start]].end_minute;
            let mut group_end_index = group_start + 1;
            while group_end_index < indices.len()
                && placements[indices[group_end_index]].start_minute < group_end
            {
                group_end = group_end.max(placements[indices[group_end_index]].end_minute);
                group_end_index += 1;
            }
            assign_overlap_lanes(&mut placements, &indices[group_start..group_end_index]);
            group_start = group_end_index;
        }
    }

    placements
}

fn assign_overlap_lanes(placements: &mut [TimedPlacement], indices: &[usize]) {
    let mut lane_ends = Vec::<i64>::new();
    for index in indices {
        let placement = &placements[*index];
        let lane = lane_ends
            .iter()
            .position(|end| *end <= placement.start_minute)
            .unwrap_or_else(|| {
                lane_ends.push(0);
                lane_ends.len() - 1
            });
        lane_ends[lane] = placement.end_minute;
        placements[*index].lane = lane;
    }

    for index in indices {
        placements[*index].lane_count = lane_ends.len().max(1);
    }
}

fn render_week_view(frame: &mut Frame<'_>, app: &mut App) {
    let area = frame.area();
    let has_sidebar = area.width >= WEEK_SIDEBAR_MIN_WIDTH;
    let horizontal = if has_sidebar {
        Layout::horizontal([Constraint::Length(WEEK_SIDEBAR_WIDTH), Constraint::Min(0)]).split(area)
    } else {
        Layout::horizontal([Constraint::Min(0)]).split(area)
    };
    let main = horizontal[horizontal.len() - 1];

    if has_sidebar {
        render_sidebar(frame, app, horizontal[0]);
    }

    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .split(main);
    render_week_header(frame, app, chunks[0]);
    render_all_day_lane(frame, app, chunks[1]);
    render_time_grid(frame, app, chunks[2]);
    frame.render_widget(
        Paragraph::new(week_footer(app, has_sidebar))
            .style(Style::default().fg(tui_color(app.palette.muted))),
        chunks[3],
    );

    if app.show_selected_details {
        render_selected_details(frame, app);
    }
    if app.show_settings {
        render_settings(frame, app);
    }
    if app.show_help {
        render_help(frame, app);
    }
}

fn render_week_header(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let end = app.week_start + Duration::days(6);
    let range = if app.week_start.year() == end.year() && app.week_start.month() == end.month() {
        format!(
            "{} {} - {}",
            app.week_start.format("%b"),
            app.week_start.day(),
            end.day()
        )
    } else {
        format!(
            "{} - {}",
            app.week_start.format("%b %-d"),
            end.format("%b %-d")
        )
    };
    let title = format!("macos-calendar-tui   < >   Today   {range}");
    let focus = match app.focus {
        WeekFocus::Header => "header",
        WeekFocus::Sidebar => "sidebar",
        WeekFocus::Grid => "grid",
    };
    let selected_event = app
        .selected_event
        .and_then(|index| app.events.get(index))
        .map(|event| truncate_to_width(&event.title, area.width.saturating_sub(28) as usize))
        .unwrap_or_else(|| "none".to_string());
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled(
                truncate_to_width(&title, area.width.saturating_sub(2) as usize),
                Style::default()
                    .fg(tui_color(app.palette.foreground))
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                format!(
                    "week of {}  |  focus: {focus}  |  selected: {selected_event}",
                    app.week_start.format("%A, %b %-d, %Y"),
                ),
                Style::default().fg(tui_color(app.palette.muted)),
            )),
        ])
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(
                    Style::default().fg(tui_color(if app.focus == WeekFocus::Header {
                        app.palette.accent
                    } else {
                        app.palette.dim
                    })),
                ),
        ),
        area,
    );
}

fn render_sidebar(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let separator = Block::default()
        .borders(Borders::RIGHT)
        .border_style(Style::default().fg(tui_color(app.palette.dim)));
    let inner = separator.inner(area);
    frame.render_widget(separator, area);

    let month_height = inner.height.min(10);
    let month_area = Rect::new(inner.x, inner.y, inner.width, month_height);
    frame.render_widget(
        Paragraph::new(mini_month_lines(
            app.month_start,
            app.selected_day,
            app.palette,
        ))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(
                    Style::default().fg(tui_color(if app.focus == WeekFocus::Sidebar {
                        app.palette.accent
                    } else {
                        app.palette.dim
                    })),
                ),
        ),
        month_area,
    );

    let content_y = month_area.bottom().saturating_add(1);
    if content_y >= inner.bottom() {
        return;
    }
    let content_area = Rect::new(inner.x, content_y, inner.width, inner.bottom() - content_y);
    let mut lines = vec![Line::styled(
        "Calendars",
        Style::default()
            .fg(tui_color(app.palette.foreground))
            .add_modifier(Modifier::BOLD),
    )];
    let mut calendars = app
        .events
        .iter()
        .map(|event| (&event.calendar_id, &event.calendar_name))
        .collect::<Vec<_>>();
    calendars.sort_unstable();
    calendars.dedup();
    for (id, name) in calendars.into_iter().take(6) {
        lines.push(Line::from(vec![
            Span::styled("■ ", Style::default().fg(calendar_color(id, app.palette))),
            Span::styled(
                truncate_to_width(name, area.width.saturating_sub(5) as usize),
                Style::default().fg(tui_color(app.palette.foreground)),
            ),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        "h/l week  [/] month",
        Style::default().fg(tui_color(app.palette.muted)),
    ));
    lines.push(Line::styled(
        "r refresh  s settings",
        Style::default().fg(tui_color(app.palette.muted)),
    ));
    frame.render_widget(Paragraph::new(lines), content_area);
}

fn mini_month_lines(
    month: NaiveDate,
    selected_day: NaiveDate,
    palette: Palette,
) -> Vec<Line<'static>> {
    let first = month_start(month);
    let mut last = first;
    while last
        .succ_opt()
        .is_some_and(|next| next.month() == first.month())
    {
        last = last.succ_opt().expect("checked successor");
    }
    let mut lines = vec![Line::styled(
        first.format("%B %Y").to_string(),
        Style::default()
            .fg(tui_color(palette.foreground))
            .add_modifier(Modifier::BOLD),
    )];
    lines.push(Line::styled(
        "Su Mo Tu We Th Fr Sa",
        Style::default().fg(tui_color(palette.muted)),
    ));
    let leading = first.weekday().num_days_from_sunday();
    for row in 0..6u32 {
        let mut spans = Vec::new();
        for column in 0..7u32 {
            let day_number = row * 7 + column;
            let date =
                first - Duration::days(i64::from(leading)) + Duration::days(i64::from(day_number));
            let style = if date == selected_day {
                Style::default()
                    .fg(Color::Black)
                    .bg(tui_color(palette.today))
                    .add_modifier(Modifier::BOLD)
            } else if date.month() == first.month() {
                Style::default().fg(tui_color(palette.foreground))
            } else {
                Style::default().fg(tui_color(palette.dim))
            };
            spans.push(Span::styled(format!("{:>2} ", date.day()), style));
        }
        lines.push(Line::from(spans));
    }
    lines
}

fn render_all_day_lane(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let events = app
        .events
        .iter()
        .enumerate()
        .filter(|(_, event)| event.all_day && event_is_in_week(event, app.week_start))
        .take(2)
        .collect::<Vec<_>>();
    let mut lines = if events.is_empty() {
        vec![Line::styled(
            "All day",
            Style::default().fg(tui_color(app.palette.dim)),
        )]
    } else {
        events
            .iter()
            .map(|(index, event)| {
                let selected = app.selected_event == Some(*index);
                let prefix = if event.is_multi_day() {
                    "multi"
                } else {
                    "all-day"
                };
                Line::from(vec![
                    Span::styled(
                        format!("{prefix:<7} "),
                        Style::default().fg(tui_color(app.palette.muted)),
                    ),
                    Span::styled(
                        truncate_to_width(&event.title, area.width.saturating_sub(12) as usize),
                        if selected {
                            event_style(event, app.palette).add_modifier(Modifier::BOLD)
                        } else {
                            event_style(event, app.palette)
                        },
                    ),
                ])
            })
            .collect()
    };
    if app
        .events
        .iter()
        .filter(|event| event.all_day && event_is_in_week(event, app.week_start))
        .count()
        > lines.len()
    {
        lines.push(Line::styled(
            "More all-day events",
            Style::default().fg(tui_color(app.palette.muted)),
        ));
    }
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::default()
                .title(" All-day ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(tui_color(app.palette.dim))),
        ),
        area,
    );
}

fn render_time_grid(frame: &mut Frame<'_>, app: &mut App, area: Rect) {
    let grid = Block::default()
        .borders(Borders::ALL)
        .border_style(
            Style::default().fg(tui_color(if app.focus == WeekFocus::Grid {
                app.palette.accent
            } else {
                app.palette.dim
            })),
        );
    let inner = grid.inner(area);
    frame.render_widget(grid, area);
    if inner.width <= TIME_GUTTER_WIDTH || inner.height == 0 {
        return;
    }

    let mut constraints = Vec::with_capacity(8);
    constraints.push(Constraint::Length(TIME_GUTTER_WIDTH));
    constraints.extend(std::iter::repeat_n(Constraint::Ratio(1, 7), 7));
    let columns = Layout::horizontal(constraints).split(inner);
    let visible_minutes = i64::from(inner.height) * WEEK_VISIBLE_MINUTES_PER_ROW;

    let time_lines = (0..inner.height)
        .map(|row| {
            let minutes = (app.time_scroll_minutes + i64::from(row) * WEEK_VISIBLE_MINUTES_PER_ROW)
                .clamp(0, 23 * 60 + 59);
            Line::styled(
                format!("{:02}:{:02}", minutes / 60, minutes % 60),
                Style::default().fg(tui_color(app.palette.muted)),
            )
        })
        .collect::<Vec<_>>();
    frame.render_widget(Paragraph::new(time_lines), columns[0]);

    let today = Local::now().date_naive();
    for day_offset in 0..7usize {
        let day = app.week_start + Duration::days(day_offset as i64);
        let column = columns[day_offset + 1];
        let label = format!(
            "{} {}",
            day.format("%a").to_string().to_uppercase(),
            day.day()
        );
        frame.render_widget(
            Block::default()
                .title(Line::styled(
                    label,
                    Style::default()
                        .fg(tui_color(if day == app.selected_day {
                            app.palette.today
                        } else if day == today {
                            app.palette.accent
                        } else {
                            app.palette.foreground
                        }))
                        .add_modifier(Modifier::BOLD),
                ))
                .borders(Borders::LEFT)
                .border_style(Style::default().fg(tui_color(app.palette.dim))),
            column,
        );
    }

    let mut placements = timed_placements(&app.events, app.week_start);
    placements.sort_by_key(|placement| {
        (
            placement.day_offset,
            placement.lane,
            placement.start_minute,
            placement.end_minute,
        )
    });
    let mut lane_bottoms = HashMap::<(u8, usize), u16>::new();

    for placement in placements {
        if placement.end_minute <= app.time_scroll_minutes
            || placement.start_minute >= app.time_scroll_minutes + visible_minutes
        {
            continue;
        }
        let event = &app.events[placement.event_index];
        let day = columns[usize::from(placement.day_offset) + 1];
        let Some(event_area) = spaced_event_rect(
            placement_rect(day, &placement, app.time_scroll_minutes, visible_minutes),
            day,
            (placement.day_offset, placement.lane),
            &mut lane_bottoms,
        ) else {
            continue;
        };
        let selected = app.selected_event == Some(placement.event_index);
        let label = if app.show_details && event_area.height >= 3 {
            format!(
                "{}\n{}",
                event.start.format("%H:%M"),
                truncate_to_width(&event.title, event_area.width as usize)
            )
        } else {
            truncate_to_width(&event.title, event_area.width as usize)
        };
        frame.render_widget(
            Paragraph::new(label)
                .style(event_style(event, app.palette))
                .block(
                    Block::default()
                        .borders(Borders::LEFT)
                        .border_style(Style::default().fg(tui_color(app.palette.dim))),
                ),
            event_area,
        );
        if selected && event_area.bottom() < day.bottom() {
            frame.render_widget(
                Paragraph::new("━".repeat(event_area.width as usize))
                    .style(Style::default().fg(tui_color(app.palette.accent))),
                Rect::new(event_area.x, event_area.bottom(), event_area.width, 1),
            );
        }
        app.event_hitboxes.push(EventHitbox {
            area: event_area,
            event_index: placement.event_index,
        });
    }

    if week_start(today) == app.week_start {
        let minute = minute_of_day(Local::now());
        if minute >= app.time_scroll_minutes && minute < app.time_scroll_minutes + visible_minutes {
            let day = usize::try_from(today.weekday().num_days_from_sunday())
                .expect("weekday fits usize");
            let y = inner.y
                + u16::try_from((minute - app.time_scroll_minutes) / WEEK_VISIBLE_MINUTES_PER_ROW)
                    .unwrap_or_default();
            let rule = "-".repeat(columns[day + 1].width as usize);
            frame.render_widget(
                Paragraph::new(rule)
                    .style(Style::default().fg(tui_color(app.palette.out_of_office))),
                Rect::new(columns[day + 1].x, y, columns[day + 1].width, 1),
            );
        }
    }
}

fn placement_rect(day: Rect, placement: &TimedPlacement, scroll: i64, visible: i64) -> Rect {
    let top = placement.start_minute.max(scroll);
    let bottom = placement.end_minute.min(scroll + visible);
    let height = i64::from(day.height).max(1);
    let y_offset = ((top - scroll) * height / visible).clamp(0, height - 1);
    let mut event_height = ((bottom - top) * height + visible - 1) / visible;
    event_height = event_height.clamp(1, height - y_offset);
    let lane_width = (u32::from(day.width) / placement.lane_count as u32).max(1) as u16;
    let x = day.x + lane_width.saturating_mul(placement.lane as u16);
    let width = if placement.lane + 1 == placement.lane_count {
        day.right().saturating_sub(x)
    } else {
        lane_width
    };
    Rect::new(
        x,
        day.y + u16::try_from(y_offset).unwrap_or_default(),
        width,
        u16::try_from(event_height).unwrap_or(1),
    )
}

fn spaced_event_rect(
    mut area: Rect,
    day: Rect,
    lane: (u8, usize),
    lane_bottoms: &mut HashMap<(u8, usize), u16>,
) -> Option<Rect> {
    if area.width == 0 || area.height == 0 {
        return None;
    }

    let next_available = lane_bottoms
        .get(&lane)
        .map(|bottom| bottom.saturating_add(1))
        .unwrap_or(area.y);
    area.y = area.y.max(next_available);
    // Keep a dedicated row below every card for separation and the selection rule.
    let card_bottom_limit = day.bottom().saturating_sub(EVENT_CARD_SEPARATOR_ROWS);
    if area.y >= card_bottom_limit {
        return None;
    }
    area.height = area.height.min(card_bottom_limit - area.y);
    if area.height == 0 {
        return None;
    }

    lane_bottoms.insert(lane, area.bottom());
    Some(area)
}

fn calendar_color(id: &str, palette: Palette) -> Color {
    let colors = [
        palette.accent,
        palette.today,
        palette.birthday,
        palette.focus,
        palette.travel,
        palette.meeting,
    ];
    let hash = id.bytes().fold(0usize, |value, byte| {
        value.wrapping_mul(31) + usize::from(byte)
    });
    tui_color(colors[hash % colors.len()])
}

fn event_style(event: &CalendarEvent, palette: Palette) -> Style {
    Style::default()
        .fg(Color::Black)
        .bg(calendar_color(&event.calendar_id, palette))
}

fn week_footer(app: &App, sidebar: bool) -> String {
    let focus_help = match app.focus {
        WeekFocus::Header => "Header: h/l week",
        WeekFocus::Sidebar => "Month: arrows day, j/k week",
        WeekFocus::Grid => "Grid: arrows time",
    };
    let mut parts = vec![
        "q quit",
        focus_help,
        "[/] month",
        "n event",
        "t today",
        "r refresh",
        "s settings",
        "Tab focus",
        "Esc close",
        "Enter details",
    ];
    if !sidebar {
        parts.push("agenda on small terminals");
    }
    if let Some(message) = &app.notification {
        parts.push(message);
    }
    truncate_to_width(&parts.join("  |  "), 240)
}

fn render_selected_details(frame: &mut Frame<'_>, app: &App) {
    let Some(event) = app.selected_event.and_then(|index| app.events.get(index)) else {
        return;
    };
    let area = frame.area();
    let popup = centered_rect(area, 58, 44);
    let content_width = popup.width.saturating_sub(6) as usize;
    let section_label = Style::default()
        .fg(tui_color(app.palette.muted))
        .add_modifier(Modifier::BOLD);
    let value_style = Style::default().fg(tui_color(app.palette.foreground));
    let mut lines = vec![
        Line::from(vec![
            Span::styled(
                "■ ",
                Style::default().fg(calendar_color(&event.calendar_id, app.palette)),
            ),
            Span::styled(
                truncate_to_width(&event.title, content_width.saturating_sub(2)),
                value_style.add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::styled(
            if event.all_day {
                format!("{}  All day", event.start.format("%A, %B %-d"))
            } else {
                format!(
                    "{}  {} - {}",
                    event.start.format("%A, %B %-d"),
                    event.start.format("%H:%M"),
                    event
                        .end
                        .map(|end| end.format("%H:%M").to_string())
                        .unwrap_or_else(|| "Unspecified".to_string())
                )
            },
            value_style,
        ),
        Line::raw(""),
        Line::styled("CALENDAR", section_label),
        Line::styled(
            truncate_to_width(
                &format!("{}  ·  {}", event.calendar_name, event.source),
                content_width,
            ),
            value_style,
        ),
    ];
    if let Some(location) = event.location.as_deref() {
        lines.extend([
            Line::raw(""),
            Line::styled("LOCATION", section_label),
            Line::styled(truncate_to_width(location, content_width), value_style),
        ]);
    }
    if let Some(minutes) = event.duration_minutes() {
        lines.extend([
            Line::raw(""),
            Line::styled("DURATION", section_label),
            Line::styled(format_duration(minutes), value_style),
        ]);
    }
    if event.has_meet {
        lines.extend([
            Line::raw(""),
            Line::styled("VIDEO CONFERENCE", section_label),
            Line::styled("Available from this calendar event", value_style),
        ]);
    }
    lines.extend([
        Line::raw(""),
        Line::styled(
            "Enter or Esc closes  |  q exits",
            Style::default().fg(tui_color(app.palette.muted)),
        ),
    ]);
    frame.render_widget(Clear, popup);
    frame.render_widget(
        Paragraph::new(lines)
            .block(
                Block::default()
                    .title(" Event details ")
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(tui_color(app.palette.accent))),
            )
            .style(Style::default().bg(Color::Rgb(25, 27, 31))),
        popup,
    );
}

fn render_settings(frame: &mut Frame<'_>, app: &App) {
    let popup = centered_rect(frame.area(), 54, 42);
    let detail_state = if app.show_details { "on" } else { "off" };
    frame.render_widget(Clear, popup);
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(
                "Display",
                Style::default()
                    .fg(tui_color(app.palette.foreground))
                    .add_modifier(Modifier::BOLD),
            ),
            Line::raw(format!("d  Event details: {detail_state}")),
            Line::raw("r  Re-query the selected calendar source"),
            Line::raw("[ / ]  Move the visible month"),
            Line::raw("h / l  Move the visible week"),
            Line::styled(
                "s closes settings  |  q exits",
                Style::default().fg(tui_color(app.palette.muted)),
            ),
        ])
        .block(
            Block::default()
                .title(" Settings ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(tui_color(app.palette.accent))),
        )
        .style(Style::default().bg(Color::Rgb(25, 27, 31))),
        popup,
    );
}

fn render_help(frame: &mut Frame<'_>, app: &App) {
    let popup = centered_rect(frame.area(), 66, 64);
    frame.render_widget(Clear, popup);
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(
                "Navigation",
                Style::default()
                    .fg(tui_color(app.palette.foreground))
                    .add_modifier(Modifier::BOLD),
            ),
            Line::raw("f  Cycle Header, Month, and Grid focus"),
            Line::raw("Header: h/l or Left/Right moves week"),
            Line::raw("Month: arrows or h/j/k/l moves selected day"),
            Line::raw("Grid: arrows or j/k scrolls time"),
            Line::raw("[ / ]  Move visible month"),
            Line::raw("t or Home  Return to today"),
            Line::styled(
                "Events",
                Style::default()
                    .fg(tui_color(app.palette.foreground))
                    .add_modifier(Modifier::BOLD),
            ),
            Line::raw("Tab / Shift-Tab  Select next / previous event"),
            Line::raw("Left click  Open details for a timed event card"),
            Line::raw("Enter  Toggle selected-event details"),
            Line::styled(
                "Actions",
                Style::default()
                    .fg(tui_color(app.palette.foreground))
                    .add_modifier(Modifier::BOLD),
            ),
            Line::raw("r  Refresh calendar data"),
            Line::raw("s  Settings"),
            Line::raw("?  Close this help"),
            Line::raw("Esc  Dismiss dialog   q  Quit"),
        ])
        .block(
            Block::default()
                .title(" Keyboard and Mouse Help ")
                .borders(Borders::ALL)
                .border_style(Style::default().fg(tui_color(app.palette.accent))),
        )
        .style(Style::default().bg(Color::Rgb(25, 27, 31))),
        popup,
    );
}

fn centered_rect(area: Rect, width_percent: u16, height_percent: u16) -> Rect {
    let width = area
        .width
        .saturating_mul(width_percent)
        .saturating_div(100)
        .max(20);
    let height = area
        .height
        .saturating_mul(height_percent)
        .saturating_div(100)
        .max(5);
    Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width.min(area.width),
        height.min(area.height),
    )
}

fn render(frame: &mut Frame<'_>, app: &mut App) {
    let area = frame.area();
    app.event_hitboxes.clear();
    if app_week_mode(area) {
        render_week_view(frame, app);
        return;
    }
    let width = area.width as usize;

    if area.height < 2 {
        let line = if app.events.is_empty() {
            "No upcoming appointments. q quit"
        } else {
            "Upcoming appointments. q quit"
        };
        frame.render_widget(Paragraph::new(truncate_to_width(line, width)), area);
        app.last_plan = PlanSummary::default();
        return;
    }

    let chunks = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).split(area);

    let (body_lines, summary) = build_body_plan(
        &app.events,
        app.start_index,
        app.period_end_index,
        app.show_details,
        chunks[0].height as usize,
        width,
        app.palette,
    );
    app.last_plan = summary;

    frame.render_widget(Paragraph::new(body_lines), chunks[0]);
    frame.render_widget(
        Paragraph::new(footer_text(app, width))
            .style(Style::default().fg(tui_color(app.palette.muted))),
        chunks[1],
    );
    if app.show_settings {
        render_settings(frame, app);
    }
}

fn build_body_plan(
    events: &[CalendarEvent],
    start_index: usize,
    period_end_index: Option<usize>,
    show_details: bool,
    body_rows: usize,
    width: usize,
    palette: Palette,
) -> (Vec<Line<'static>>, PlanSummary) {
    if body_rows == 0 {
        return (Vec::new(), PlanSummary::default());
    }

    if width < MIN_BODY_WIDTH || body_rows < MIN_BODY_ROWS {
        return (
            vec![Line::from(Span::styled(
                truncate_to_width("Terminal too small.", width),
                Style::default().fg(tui_color(palette.muted)),
            ))],
            PlanSummary::default(),
        );
    }

    if events.is_empty() {
        let mut lines = vec![Line::from(Span::styled(
            "No upcoming appointments.",
            Style::default().fg(tui_color(palette.foreground)),
        ))];

        if body_rows > 1 {
            lines.push(Line::from(Span::styled(
                "Your calendar is clear.",
                Style::default().fg(tui_color(palette.dim)),
            )));
        }

        return (lines, PlanSummary::default());
    }

    let start_index = start_index.min(events.len().saturating_sub(1));
    let mut lines = Vec::with_capacity(body_rows);
    let mut current_day = None::<NaiveDate>;
    let mut index = start_index;
    let end_index = period_end_index.unwrap_or(events.len()).min(events.len());
    let mut summary = PlanSummary::default();
    let today = Local::now().date_naive();

    while index < end_index {
        let event = &events[index];
        let event_day = event.start_date();
        let needs_day_header = current_day != Some(event_day);
        let needed_rows = usize::from(needs_day_header) + 1;

        if lines.len() + needed_rows > body_rows {
            summary.first_hidden = Some(index);
            break;
        }

        if needs_day_header {
            lines.push(day_header(event_day, today, width, palette));
            current_day = Some(event_day);
        }

        lines.push(event_line(event, show_details, width, palette));
        summary.last_visible = Some(index);
        index += 1;
    }

    fill_more_summary(events, &mut summary, today);
    (lines, summary)
}

fn day_header(date: NaiveDate, today: NaiveDate, width: usize, palette: Palette) -> Line<'static> {
    let label = day_label(date, today);
    let color = if date == today {
        palette.today
    } else {
        palette.accent
    };

    Line::from(Span::styled(
        truncate_to_width(&label, width),
        Style::default()
            .fg(tui_color(color))
            .add_modifier(Modifier::BOLD),
    ))
}

fn event_line(
    event: &CalendarEvent,
    show_details: bool,
    width: usize,
    palette: Palette,
) -> Line<'static> {
    let category = event.category();
    let marker = if width >= CATEGORY_MARKER_MIN_WIDTH {
        "▏ "
    } else {
        ""
    };
    let marker_width = UnicodeWidthStr::width(marker);

    if width < COMPACT_EVENT_WIDTH {
        return Line::from(Span::styled(
            truncate_to_width(&event.title, width),
            title_style(category, palette),
        ));
    }

    let time_label = time_label(event);
    let time_column = format!("{time_label:<7}");
    let prefix_width = marker_width + UnicodeWidthStr::width(time_column.as_str()) + 1;
    let meta = meta_label(event, show_details, width);
    let meta_width = UnicodeWidthStr::width(meta.as_str());
    let show_meta = !meta.is_empty() && width > prefix_width + meta_width + META_MIN_TITLE_GAP;
    let title_width = if show_meta {
        width.saturating_sub(prefix_width + meta_width + 2)
    } else {
        width.saturating_sub(prefix_width)
    };
    let title = truncate_to_width(&event.title, title_width);
    let used = prefix_width + UnicodeWidthStr::width(title.as_str());

    let mut spans = Vec::new();

    if !marker.is_empty() {
        spans.push(Span::styled(
            marker,
            Style::default().fg(tui_color(palette.category_color(category))),
        ));
    }

    spans.extend([
        Span::styled(time_column, time_style(category, palette)),
        Span::raw(" "),
        Span::styled(title, title_style(category, palette)),
    ]);

    if show_meta {
        let padding = width.saturating_sub(used + meta_width).max(1);
        spans.push(Span::raw(" ".repeat(padding)));
        spans.push(Span::styled(
            meta,
            Style::default().fg(tui_color(palette.dim)),
        ));
    }

    Line::from(spans)
}

fn tui_color(color: RgbColor) -> Color {
    Color::Rgb(color.red, color.green, color.blue)
}

fn time_style(category: EventCategory, palette: Palette) -> Style {
    match category {
        EventCategory::Holiday | EventCategory::OutOfOffice => {
            Style::default().fg(tui_color(palette.category_color(category)))
        }
        _ => Style::default().fg(tui_color(palette.muted)),
    }
}

fn title_style(category: EventCategory, palette: Palette) -> Style {
    match category {
        EventCategory::Holiday => Style::default()
            .fg(tui_color(palette.foreground))
            .add_modifier(Modifier::BOLD),
        EventCategory::OutOfOffice => Style::default()
            .fg(tui_color(palette.foreground))
            .add_modifier(Modifier::ITALIC),
        _ => Style::default().fg(tui_color(palette.foreground)),
    }
}

fn meta_label(event: &CalendarEvent, show_details: bool, width: usize) -> String {
    if !show_details {
        return String::new();
    }

    let mut parts = Vec::new();

    if let Some(minutes) = event.duration_minutes() {
        parts.push(format_duration(minutes));
    }

    if event.has_meet {
        parts.push("Meet".to_string());
    }

    if width >= SOURCE_META_MIN_WIDTH {
        parts.push(format!("{} · {}", event.source, event.calendar_name));
    }

    if width >= LOCATION_META_MIN_WIDTH
        && let Some(location) = event
            .location
            .as_deref()
            .filter(|location| !location.is_empty())
    {
        parts.push(location.to_string());
    }

    parts.join(" · ")
}

fn fill_more_summary(events: &[CalendarEvent], summary: &mut PlanSummary, today: NaiveDate) {
    let (Some(first_hidden), Some(last_visible)) = (summary.first_hidden, summary.last_visible)
    else {
        return;
    };

    let hidden_day = events[first_hidden].start_date();
    let visible_day = events[last_visible].start_date();

    if hidden_day == visible_day {
        summary.can_more = true;
        summary.more_hidden_count = events[first_hidden..]
            .iter()
            .take_while(|event| event.start_date() == hidden_day)
            .count();
        summary.more_end_index = Some(first_hidden + summary.more_hidden_count);
        summary.more_label = Some(if hidden_day == today {
            "today".to_string()
        } else {
            "that day".to_string()
        });
        return;
    }

    let hidden_week = hidden_day.iso_week();
    let visible_week = visible_day.iso_week();
    if hidden_week.year() == visible_week.year() && hidden_week.week() == visible_week.week() {
        let today_week = today.iso_week();
        summary.can_more = true;
        summary.more_hidden_count = events[first_hidden..]
            .iter()
            .take_while(|event| {
                let week = event.start_date().iso_week();
                week.year() == hidden_week.year() && week.week() == hidden_week.week()
            })
            .count();
        summary.more_end_index = Some(first_hidden + summary.more_hidden_count);
        summary.more_label = Some(
            if hidden_week.year() == today_week.year() && hidden_week.week() == today_week.week() {
                "this week"
            } else {
                "that week"
            }
            .to_string(),
        );
        return;
    }

    summary.can_more = true;
    summary.more_hidden_count = events.len().saturating_sub(first_hidden);
    summary.more_end_index = None;
    summary.more_label = Some("later".to_string());
}

fn footer_text(app: &App, width: usize) -> String {
    let mut parts = vec!["q quit".to_string()];

    if app.start_index > 0 {
        parts.push("0 top".to_string());
    }

    if app.last_plan.can_more {
        let label = app.last_plan.more_label.as_deref().unwrap_or("this period");
        parts.push(format!(
            "m more · {} hidden {label}",
            app.last_plan.more_hidden_count
        ));
    } else if let Some(last_visible) = app.last_plan.last_visible
        && app.last_plan.first_hidden.is_some()
    {
        let date = app.events[last_visible].start_date();
        parts.push(format!("showing through {}", compact_day_label(date)));
    }

    let full = parts.join(" · ");
    if width < FOOTER_TINY_WIDTH {
        truncate_to_width("q", width)
    } else if width < FOOTER_COMPACT_WIDTH {
        let compact = if app.last_plan.can_more {
            "q · m"
        } else {
            "q"
        };
        truncate_to_width(compact, width)
    } else {
        truncate_to_width(&full, width)
    }
}

fn truncate_to_width(value: &str, max_width: usize) -> String {
    if UnicodeWidthStr::width(value) <= max_width {
        return value.to_string();
    }

    if max_width == 0 {
        return String::new();
    }

    if max_width == 1 {
        return "…".to_string();
    }

    let mut out = String::new();
    let mut used = 0usize;
    let ellipsis_width = 1usize;

    for ch in value.chars() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + ch_width + ellipsis_width > max_width {
            break;
        }

        out.push(ch);
        used += ch_width;
    }

    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Local, LocalResult, TimeZone};
    use ratatui::{Terminal, backend::TestBackend};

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
    fn truncate_to_width_preserves_display_width_budget() {
        assert_eq!(truncate_to_width("abcdef", 4), "abc…");
        assert_eq!(truncate_to_width("abcdef", 1), "…");
        assert_eq!(truncate_to_width("abcdef", 0), "");
        assert!(UnicodeWidthStr::width(truncate_to_width("a界b", 3).as_str()) <= 3);
    }

    #[test]
    fn more_can_advance_to_later_days_when_next_hidden_event_is_not_same_week() {
        let events = vec![
            crate::calendar::test_event("First", local_datetime(2026, 1, 1, 9, 0)),
            crate::calendar::test_event("Later", local_datetime(2026, 2, 1, 9, 0)),
            crate::calendar::test_event("Latest", local_datetime(2026, 3, 1, 9, 0)),
        ];

        let (_lines, summary) = build_body_plan(&events, 0, None, false, 2, 80, Palette::DEFAULT);

        assert_eq!(summary.first_hidden, Some(1));
        assert!(summary.can_more);
        assert_eq!(summary.more_hidden_count, 2);
        assert_eq!(summary.more_label.as_deref(), Some("later"));
        assert_eq!(summary.more_end_index, None);
    }

    #[test]
    fn body_plan_uses_selected_theme_colors() {
        let events = vec![crate::calendar::test_event(
            "Vacation",
            local_datetime(2026, 8, 1, 9, 0),
        )];

        let (lines, _summary) = build_body_plan(&events, 0, None, false, 2, 80, Palette::NERV);

        assert_eq!(lines[0].spans[0].style.fg, Some(Color::Rgb(0, 255, 135)));
        assert_eq!(lines[1].spans[0].style.fg, Some(Color::Rgb(255, 0, 0)));
        assert_eq!(lines[1].spans[1].style.fg, Some(Color::Rgb(255, 0, 0)));
    }

    #[test]
    fn week_mode_requires_a_readable_desktop_terminal() {
        assert!(app_week_mode(Rect::new(
            0,
            0,
            WEEK_MIN_WIDTH,
            WEEK_MIN_HEIGHT
        )));
        assert!(!app_week_mode(Rect::new(
            0,
            0,
            WEEK_MIN_WIDTH - 1,
            WEEK_MIN_HEIGHT
        )));
        assert!(!app_week_mode(Rect::new(
            0,
            0,
            WEEK_MIN_WIDTH,
            WEEK_MIN_HEIGHT - 1
        )));
    }

    #[test]
    fn timed_placements_assign_separate_lanes_for_overlaps() {
        let start = local_datetime(2026, 7, 26, 9, 0);
        let mut first = crate::calendar::test_event("First", start);
        first.end = Some(start + Duration::hours(2));
        let mut second = crate::calendar::test_event("Second", start + Duration::minutes(30));
        second.end = Some(start + Duration::hours(2));
        let third = crate::calendar::test_event("Third", start + Duration::hours(3));

        let placements = timed_placements(&[first, second, third], week_start(start.date_naive()));

        assert_eq!(placements.len(), 3);
        assert_eq!(placements[0].lane_count, 2);
        assert_eq!(placements[1].lane_count, 2);
        assert_ne!(placements[0].lane, placements[1].lane);
        assert_eq!(placements[2].lane, 0);
        assert_eq!(placements[2].lane_count, 1);
    }

    #[test]
    fn timed_placements_split_multi_day_events_at_midnight() {
        let start = local_datetime(2026, 7, 26, 23, 0);
        let mut event = crate::calendar::test_event("Overnight", start);
        event.end = Some(local_datetime(2026, 7, 27, 1, 0));

        let placements = timed_placements(&[event], week_start(start.date_naive()));

        assert_eq!(placements.len(), 2);
        assert_eq!(
            (placements[0].start_minute, placements[0].end_minute),
            (23 * 60, 24 * 60)
        );
        assert_eq!(
            (placements[1].start_minute, placements[1].end_minute),
            (0, 60)
        );
    }

    #[test]
    fn fetched_week_bounds_cover_the_visible_event_range() {
        let events = vec![
            crate::calendar::test_event("First", local_datetime(2026, 7, 29, 9, 0)),
            crate::calendar::test_event("Later", local_datetime(2026, 8, 12, 9, 0)),
        ];

        let (first, last) = fetched_week_bounds(
            &events,
            week_start(local_datetime(2026, 7, 28, 0, 0).date_naive()),
        );

        assert_eq!(
            first,
            NaiveDate::from_ymd_opt(2026, 7, 26).expect("valid date")
        );
        assert_eq!(
            last,
            NaiveDate::from_ymd_opt(2026, 8, 9).expect("valid date")
        );
    }

    #[test]
    fn month_navigation_changes_the_visible_week_within_fetch_bounds() {
        let range_start = NaiveDate::from_ymd_opt(2026, 7, 1).expect("valid date");
        let range_end = NaiveDate::from_ymd_opt(2026, 9, 30).expect("valid date");
        let mut app = App::new(Vec::new(), false, Palette::DEFAULT, range_start, range_end);
        app.week_start = NaiveDate::from_ymd_opt(2026, 7, 26).expect("valid date");
        app.month_start = month_start(app.week_start);
        app.selected_day = app.week_start;

        app.move_month(1);

        assert_eq!(
            app.month_start,
            NaiveDate::from_ymd_opt(2026, 8, 1).expect("valid date")
        );
        assert_eq!(
            app.week_start,
            NaiveDate::from_ymd_opt(2026, 7, 26).expect("valid date")
        );
        app.move_month(1);
        assert_eq!(
            app.month_start,
            NaiveDate::from_ymd_opt(2026, 9, 1).expect("valid date")
        );
        assert_eq!(
            app.week_start,
            NaiveDate::from_ymd_opt(2026, 8, 30).expect("valid date")
        );
    }

    #[test]
    fn week_navigation_uses_fetch_window_when_no_events_exist() {
        let range_start = NaiveDate::from_ymd_opt(2026, 7, 1).expect("valid date");
        let range_end = NaiveDate::from_ymd_opt(2026, 7, 31).expect("valid date");
        let mut app = App::new(Vec::new(), false, Palette::DEFAULT, range_start, range_end);
        app.week_start = NaiveDate::from_ymd_opt(2026, 7, 12).expect("valid date");
        app.selected_day = app.week_start;

        app.move_week(1);

        assert_eq!(
            app.week_start,
            NaiveDate::from_ymd_opt(2026, 7, 19).expect("valid date")
        );
        assert_eq!(app.notification, None);
    }

    #[test]
    fn sidebar_day_navigation_moves_one_day_and_updates_the_week() {
        let range_start = NaiveDate::from_ymd_opt(2026, 7, 1).expect("valid date");
        let range_end = NaiveDate::from_ymd_opt(2026, 7, 31).expect("valid date");
        let mut app = App::new(Vec::new(), false, Palette::DEFAULT, range_start, range_end);
        app.set_selected_day(NaiveDate::from_ymd_opt(2026, 7, 18).expect("valid date"));

        app.move_day(1);

        assert_eq!(
            app.selected_day,
            NaiveDate::from_ymd_opt(2026, 7, 19).expect("valid date")
        );
        assert_eq!(
            app.week_start,
            NaiveDate::from_ymd_opt(2026, 7, 19).expect("valid date")
        );
    }

    #[test]
    fn focus_cycles_through_actionable_regions() {
        let range_start = NaiveDate::from_ymd_opt(2026, 7, 1).expect("valid date");
        let range_end = NaiveDate::from_ymd_opt(2026, 7, 31).expect("valid date");
        let mut app = App::new(Vec::new(), false, Palette::DEFAULT, range_start, range_end);

        app.cycle_focus(false);
        assert_eq!(app.focus, WeekFocus::Header);
        app.cycle_focus(false);
        assert_eq!(app.focus, WeekFocus::Sidebar);
        app.cycle_focus(false);
        assert_eq!(app.focus, WeekFocus::Grid);
    }

    #[test]
    fn tab_event_selection_keeps_the_month_cursor_in_place() {
        let first = crate::calendar::test_event("First", local_datetime(2026, 7, 20, 9, 0));
        let second = crate::calendar::test_event("Second", local_datetime(2026, 7, 22, 9, 0));
        let range_start = NaiveDate::from_ymd_opt(2026, 7, 19).expect("valid date");
        let range_end = NaiveDate::from_ymd_opt(2026, 7, 25).expect("valid date");
        let mut app = App::new(
            vec![first, second],
            false,
            Palette::DEFAULT,
            range_start,
            range_end,
        );
        app.selected_event = Some(0);
        app.selected_day = NaiveDate::from_ymd_opt(2026, 7, 21).expect("valid date");
        app.month_start = month_start(app.selected_day);

        app.select_next_event();

        assert_eq!(app.selected_event, Some(1));
        assert_eq!(
            app.selected_day,
            NaiveDate::from_ymd_opt(2026, 7, 21).expect("valid date")
        );
    }

    #[test]
    fn replacing_events_updates_the_navigable_range() {
        let original = crate::calendar::test_event("Original", local_datetime(2026, 7, 20, 9, 0));
        let refreshed = crate::calendar::test_event("Refreshed", local_datetime(2026, 8, 1, 9, 0));
        let mut app = App::new(
            vec![original],
            false,
            Palette::DEFAULT,
            NaiveDate::from_ymd_opt(2026, 7, 19).expect("valid date"),
            NaiveDate::from_ymd_opt(2026, 7, 25).expect("valid date"),
        );

        app.replace_events(
            vec![refreshed],
            NaiveDate::from_ymd_opt(2026, 8, 1).expect("valid date"),
            NaiveDate::from_ymd_opt(2026, 8, 7).expect("valid date"),
        );

        assert_eq!(
            app.range_start,
            NaiveDate::from_ymd_opt(2026, 8, 1).expect("valid date")
        );
        assert_eq!(
            app.week_start,
            NaiveDate::from_ymd_opt(2026, 7, 26).expect("valid date")
        );
        assert_eq!(app.selected_event, Some(0));
    }

    #[test]
    fn clicking_an_event_hitbox_selects_it_and_opens_details() {
        let event = crate::calendar::test_event("Clickable", local_datetime(2026, 7, 20, 9, 0));
        let date = event.start_date();
        let mut app = App::new(vec![event], false, Palette::DEFAULT, date, date);
        app.event_hitboxes.push(EventHitbox {
            area: Rect::new(20, 8, 12, 3),
            event_index: 0,
        });

        assert!(app.select_event_at(24, 9));
        assert_eq!(app.selected_event, Some(0));
        assert!(app.show_selected_details);
    }

    #[test]
    fn spaced_event_rect_reserves_a_separator_row_between_cards() {
        let day = Rect::new(0, 0, 10, 8);
        let mut lane_bottoms = HashMap::new();
        let first = spaced_event_rect(Rect::new(0, 0, 10, 3), day, (0, 0), &mut lane_bottoms)
            .expect("first card fits");
        let second = spaced_event_rect(Rect::new(0, 2, 10, 3), day, (0, 0), &mut lane_bottoms)
            .expect("second card fits below the separator");

        assert_eq!(second.y, first.bottom() + EVENT_CARD_SEPARATOR_ROWS);
        assert!(second.bottom() < day.bottom());
    }

    #[test]
    fn week_view_renders_on_a_desktop_test_backend() {
        let start = local_datetime(2026, 7, 26, 9, 0);
        let mut timed = crate::calendar::test_event("Planning", start);
        timed.end = Some(start + Duration::hours(2));
        let mut all_day = crate::calendar::test_event("Holiday", start);
        all_day.all_day = true;
        let mut app = App::new(
            vec![timed, all_day],
            true,
            Palette::DEFAULT,
            start.date_naive(),
            start.date_naive() + Duration::days(7),
        );
        app.week_start = week_start(start.date_naive());
        let backend = TestBackend::new(120, 36);
        let mut terminal = Terminal::new(backend).expect("test terminal");

        terminal
            .draw(|frame| render(frame, &mut app))
            .expect("week view renders");
    }
}
