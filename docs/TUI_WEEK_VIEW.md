# Google Calendar-Inspired TUI Plan

## Goal

Evolve `--tui` from a screen-fitting agenda list into a read-only, desktop-sized
week calendar inspired by the supplied Google Calendar reference. The reference
informs layout hierarchy and interaction density only; this application must not
use Google branding, mimic unavailable Google-only data, or create, edit, or
delete calendar data.

The implementation continues to use the existing [Ratatui](https://ratatui.rs/)
terminal UI library and Crossterm backend. It does not add a second TUI library.

## Product Boundaries

- Fetch once at startup and render locally. Date navigation changes only the
  visible portion of the already-fetched range. The explicit `r` command may
  repeat the original bounded query or ICS fetch, but it never enables polling or
  background synchronization.
- Keep every source read-only. Do not render a Create control, editable event
  controls, RSVP actions, attendee search, booking pages, or account management.
- Preserve `--tui` as the entry point. Do not add CLI flags until the week view
  proves that a separate view-selection option is needed.
- Continue sanitizing all calendar-provided text before it reaches labels, event
  blocks, error states, or the calendar legend.
- EventKit does not supply reliable cross-provider calendar colors in the current
  model. Assign deterministic colors from the selected Ratatui palette using the
  sanitized calendar ID; do not claim these are provider colors.

## Desktop Layout

At a usable desktop terminal size, render three regions that echo the reference:

```text
+------------------+---------------------------------------------------+
| sidebar          | header: < >  Today        Jul 26 - Aug 1, 2026   |
| mini month       +---------------------------------------------------+
| calendar legend  | all-day lane                                     |
| key help         +------+-------+-------+-------+-------+-------+--+
|                  | time | Sun   | Mon   | Tue   | Wed   | Thu ...   |
|                  | grid | events are positioned by day and time     |
+------------------+---------------------------------------------------+
```

- The header shows a compact application label, previous/next week controls,
  Today, and the visible seven-day date range.
- The sidebar contains a miniature month, a color legend for fetched calendars,
  and concise keyboard help. It does not expose unsupported Google Calendar
  controls from the reference image.
- The main panel uses seven day columns, a time gutter, a capped all-day lane,
  and a vertically scrollable timed-event grid.
- Timed event blocks show a clipped title and start time. `--details` may add
  location or duration only when the block has room.
- Simultaneous events share deterministic lanes inside a day column. Overflow
  appears as a compact count indicator rather than overlapping text.
- A current-time rule is shown only when the current local time lies in the
  selected week and within the visible scroll range.

## Interaction

| Input | Planned behavior |
| --- | --- |
| Tab/Shift-Tab | Select the next or previous event; a contrasting solid rule appears directly below its card. |
| `f` | Cycle Header, Month, and Grid focus; the active border and footer describe its controls. |
| Header focus: Left/Right or `h`/`l` | Move one visible week within the fetched range. |
| Month focus: arrows or `h`/`j`/`k`/`l` | Move the selected day by one day or one week. |
| `t` or Home | Return to the week containing today when it was fetched. |
| Grid focus: Up/Down or `k`/`j` | Scroll the timed grid by a fixed time increment. |
| Page Up/Page Down | Scroll the timed grid by one viewport. |
| `[`/`]` | Move the mini-month backward or forward and select its first visible week. |
| `r` | Ask EventKit to refresh remote sources, then re-query the original bounded calendar source and show a notification. ICS re-fetches its configured source. |
| `s` | Open or close the settings dialog; `d` toggles detail text inside it. |
| `?` | Open or close the keyboard and mouse command cheatsheet. |
| Left-click event card | Select a timed event card and open its details. |
| Enter | Center the selected event in the grid and reveal its safe details. |
| Esc | Dismiss settings or selected-event details; otherwise show a quit hint. |
| `q` | Exit and restore the terminal. |

Navigation outside the fetched date range must show a muted boundary message. It
must not silently fetch more data, prompt for EventKit access, or make network
requests. Only the explicit `r` command re-queries the source.

## Responsive Behavior

- Full week grid: use when the terminal can preserve readable day columns, a
  time gutter, and at least several timed rows.
- Compact week: hide the sidebar and reduce event metadata before reducing the
  number of visible days.
- Agenda fallback: retain the current paginated agenda renderer for narrow or
  short terminals where a week grid would be unreadable.
- Tiny terminal: retain the existing concise too-small state and quit hint.
- Recompute layout on every terminal resize without refetching or losing the
  selected date, event, or time-scroll state.

## Architecture

- Keep provider access in `eventkit.rs` and `ics.rs`. The new view consumes only
  normalized `CalendarEvent` values.
- Keep date-window selection, event placement, overlap lane assignment, clipping,
  and responsive layout planning as pure functions in `ui.rs` or a focused
  presentation-only module.
- Keep terminal setup, alternate-screen cleanup, input polling, and Ratatui
  rendering in the existing TUI runtime boundary.
- Preserve plain stdout output exactly; this work changes `--tui` only.

## Delivery Slices

1. Complete pure week-window, all-day, timed-event placement, overlap-lane, and
   terminal-breakpoint helpers with unit tests.
2. Complete the static header, mini month, calendar legend, week columns, and
   time grid using Ratatui widgets.
3. Complete all-day and timed event blocks with clipping, deterministic colors,
   overlap handling, and a current-time rule.
4. Complete keyboard focus, bounded week/time navigation, selection details,
   resize behavior, and the agenda fallback.
5. Manually test the visual hierarchy, keyboard operation, contrast, alternate
   screen restoration, and narrow-terminal fallback on macOS Terminal and a
   second common terminal emulator.

## Acceptance Criteria

- A normal desktop terminal presents a readable seven-day calendar with a
  header, time grid, all-day lane, mini month, and calendar legend.
- All events originate from the existing bounded fetch and remain read-only.
- Overlapping, all-day, multi-day, empty, and long-title events remain legible
  without text escaping their assigned cells. Timed cards keep a dedicated row
  between adjacent cards in the same lane.
- Every control has a keyboard equivalent and a visible quit path.
- The mini month highlights only the selected day, and its keyboard focus moves
  that day without requiring an event to exist on it.
- Narrow and tiny terminals fall back gracefully instead of drawing a broken
  calendar grid.
- Pure layout and interaction state tests cover the edge cases above; native
  EventKit behavior remains covered by the existing manual macOS smoke test.
