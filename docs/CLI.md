# CLI Specification

## Command

```text
macos-calendar-tui [OPTIONS]
```

## Options

| Option | Contract |
| --- | --- |
| `-c, --calendar <FILTER>` | Repeatable and comma-separated EventKit calendar filter. Exact identifier/title wins; otherwise one unique case-insensitive substring is required. |
| `--list-calendars` | Print usable EventKit calendars as title, identifier, and source; do not fetch events. |
| `--ics <URL>` | Repeatable private ICS source. Conflicts with `--calendar` and `--list-calendars`; skips EventKit entirely. |
| `--details` | Add duration, source, calendar, and location columns where available. |
| `--tui` | Open the interactive week calendar on readable desktop terminals; it falls back to the terminal-fitting agenda when a grid is not readable. |
| `--theme <THEME>` | Select `default`, `evangelion`, or `nerv`. Explicit value wins over `TCLOCK_WIDGET_THEME`. |
| `--no-color` | Disable stdout ANSI colors. `NO_COLOR` has the same stdout effect. |
| `--fetch-days <DAYS>` | Inclusive future lookahead. Values lower than one clamp to one. |
| `-h, --help` | Print usage without querying EventKit or asking for permission. |
| `-V, --version` | Print version without querying EventKit or asking for permission. |

## Removed Options

- `--account`: GOA account selection is not a macOS Calendar concept.
- `--list-accounts`: replaced by `--list-calendars`.
- `--all-calendars`: EventKit cannot reliably reproduce Google selected/hidden
  calendar state.
- `--max-results-per-calendar`: EventKit performs a bounded date-range query,
  not paged Google API requests.

## Output Contracts

- Default output groups events by local calendar date and includes time plus
  title.
- All-day events use `all-day` as the time label.
- Empty successful queries print `No upcoming appointments.`.
- `--list-calendars` uses tab-separated machine-readable columns in this order:
  calendar title, calendar identifier, source title.
- No output may contain ANSI/OSC control sequences from provider data.

## TUI Keys

- `r`: explicitly asks EventKit to refresh remote sources before re-querying the
  original bounded source, or re-fetches the configured ICS source, then shows a
  success or failure notification. This does not start background sync or write
  calendar data.
- `s`: open or close the settings dialog; `d` toggles event detail text there.
- Tab/Shift-Tab: select the next/previous event without moving the mini-month
  cursor; the selected card has a contrasting rule directly below it. `f` cycles
  Header, Month, and Grid focus; the active region has an accent border and
  controls shown in the footer. Month focus moves one selected day with arrows or
  `h`/`j`/`k`/`l`; Header focus moves weeks; Grid focus scrolls time.
- Left-clicking a timed event card selects it and opens its details. `?` opens a
  keyboard and mouse command cheatsheet.
- `q` is the only quit key. Esc dismisses settings or event details, or shows a
  quit hint.

## Exit Behavior

- Exit `0`: successful list, empty agenda, or rendered agenda.
- Nonzero: denied/restricted EventKit access, unavailable store, bad CLI input,
  unmatched/ambiguous calendar filter, or source failure.
