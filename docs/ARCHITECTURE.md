# Architecture

## System Boundary

`macos-calendar-tui` is a terminal renderer over two read-only sources:

```text
EventKit store -------------------\
                                   -> normalized CalendarEvent list -> presentation
Explicit private ICS URLs --------/
```

EventKit is the default source. It is the macOS-owned, synchronized local store,
not a Google client. Users add and maintain accounts in Calendar.app or System
Settings. ICS is retained for explicit private feeds and testable non-store
parsing.

## Module Responsibilities

| Module | Owns | Must not own |
| --- | --- | --- |
| `main.rs` | CLI parse, source selection, initial/explicit-refresh request orchestration | EventKit calls, formatting details |
| `calendar.rs` | `CalendarEvent`, sanitization, categorization, dedupe, sorting | OS APIs, HTTP, terminal I/O |
| `eventkit.rs` | TCC authorization, EventKit calendars/events, Objective-C conversions | Rendering, duplicate policy |
| `ics.rs` | ICS network fetch, recurrence expansion, source conversion | TCC, terminal I/O |
| `display.rs` | Plain stdout labels and ANSI color policy | Data acquisition |
| `ui.rs` | Ratatui layout, input, calendar/agenda responsive presentation | Data acquisition and authorization |

## Event Model

All providers produce the same `CalendarEvent` fields:

- Required: title, start time, all-day flag, calendar name, source name, stable
  calendar ID.
- Optional: end time, location, URL/meeting indicator, provider status,
  provider event identity.
- Derived: category, duration, display date, dedupe key, sort ordering.

Provider adapters sanitize at their boundary. `calendar.rs` also preserves a
defensive sanitization layer for constructed errors and imported data.

## EventKit Adapter

The adapter has three operations:

1. Check/request Calendar full access and return a deterministic authorization
   result.
2. List event calendars with stable identifiers, titles, and source titles.
3. Query a bounded date range, optionally restricted to selected calendars, and
   convert returned `EKEvent` objects.

The adapter must use `EKEventStore` and native date predicates. It does not poll,
write, subscribe to change notifications, or keep a background process alive. An
explicit TUI refresh may repeat the same bounded query on user request.
Objective-C types stay private to `eventkit.rs`; public APIs expose Rust types.

## Source Selection

```text
--ics URL ...          -> ICS only
--list-calendars       -> EventKit calendar listing only
otherwise              -> EventKit event query
```

`--ics` conflicts with `--calendar` and `--list-calendars`. This ensures private
feed mode never touches EventKit or prompts for TCC access.

## TUI Refresh

`--tui` receives a refresh callback from `main.rs`, not direct provider access.
The `r` key repeats the original bounded EventKit query or explicitly configured
ICS fetch, then reuses the existing normalization, dedupe, and past-event filter.
The UI shows a success or safe failure notification. Refresh never writes calendar
data and does not create a background synchronization loop.

## Error Model

- Expected user states: no permission, restricted permission, no calendars,
  unmatched/ambiguous filter, invalid ICS, inaccessible ICS feed.
- Expected states return concise `anyhow` context that is sanitized and gives a
  next action.
- Provider failures can be partial only when a provider exposes independent
  sources that can safely be skipped. A total source failure must fail the run.
- Never include secret ICS URLs or unfiltered third-party payloads in errors.

## Test Strategy

- Unit tests cover event conversion helpers, filter resolution, sanitization,
  dedupe, categorization, CLI conflicts, and render layout behavior.
- EventKit is exercised through small conversion helpers using constructed test
  data where possible.
- The narrow native adapter gets a manual smoke test under a real macOS user
  session because TCC and the Calendar database cannot be safely mocked as an
  integration contract.
- The planned Ratatui week view keeps date windows, event placement, overlap
  lanes, clipping, responsive breakpoints, and keyboard state transitions pure
  so they can be unit tested without a terminal or calendar store. See
  `docs/TUI_WEEK_VIEW.md`.
