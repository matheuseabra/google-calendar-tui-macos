# macos-calendar-tui

A quiet, read-only terminal agenda for the calendars already configured in
macOS Calendar.

It queries EventKit once, renders upcoming appointments, and exits. There is no
OAuth client setup, token cache, background daemon, or calendar write access.
Use the default stdout output for scripts and widgets, or `--tui` for an
interactive terminal view that fits the available screen space.

## What It Supports

- Event calendars synced by macOS: iCloud, Google, Exchange, CalDAV,
  subscribed, and local calendars.
- One-shot agenda output grouped by local date.
- Calendar filtering by stable identifier, title, or source.
- Optional private iCalendar/ICS feeds without macOS Calendar access.
- ANSI-colored stdout and three built-in themes: `default`, `evangelion`, and
  `nerv`.
- A responsive Ratatui interface with keyboard pagination.
- Event title and metadata sanitization before terminal output.

## Requirements

- macOS 14 Sonoma or newer.
- A macOS user session. EventKit and the Calendar privacy prompt are not
  available from headless launch agents or SSH-only sessions.
- Rust 1.88 or newer when building from source.

## Install

### Release archive

Releases contain a universal binary for Apple Silicon and Intel Macs.

```bash
VERSION=0.2.0
BASE_URL="https://github.com/matheuseabra/google-calendar-tui-macos/releases/download/v${VERSION}"
ARCHIVE="macos-calendar-tui-macos-universal.tar.gz"
mkdir -p "$HOME/.local/bin"
curl -fLO "$BASE_URL/$ARCHIVE"
curl -fLO "$BASE_URL/$ARCHIVE.sha256"
shasum -a 256 -c "$ARCHIVE.sha256"
tar xzf "$ARCHIVE" macos-calendar-tui
install -m 755 macos-calendar-tui "$HOME/.local/bin/macos-calendar-tui"
rm "$ARCHIVE" "$ARCHIVE.sha256" macos-calendar-tui
```

Ensure `$HOME/.local/bin` is on your `PATH`, then confirm the installation:

```bash
macos-calendar-tui --version
```

### Build from source

```bash
git clone https://github.com/matheuseabra/google-calendar-tui-macos.git
cd google-calendar-tui-macos
cargo install --path .
```

For development from a checkout, use `cargo run --` instead.

### Homebrew (unpublished local tap)

The repository includes a Homebrew-compatible `head` formula but does not publish
a tap. Homebrew requires custom formulas to live in a tap, so create a local-only
tap from the checkout and install from it:

```bash
brew tap-new --no-git local/macos-calendar-tui
TAP_DIR="$(brew --repository local/macos-calendar-tui)"
mkdir -p "$TAP_DIR/Formula"
cp packaging/homebrew/macos-calendar-tui.rb "$TAP_DIR/Formula/"
brew install --build-from-source --HEAD local/macos-calendar-tui/macos-calendar-tui
```

This builds the current repository head with Homebrew's Rust toolchain. A future
tap can replace this command with a versioned formula that pins a release archive
and checksum. Remove the local tap with `brew untap local/macos-calendar-tui`.

## Quick Start

Run the agenda:

```bash
macos-calendar-tui
```

The first EventKit action asks macOS for Calendar access. Approve the prompt to
read calendars already configured in Calendar.app. The application is read-only
and never changes events or calendar settings.

Example output:

```text
Today
  09:00    Standup
  all-day  Some holiday

Tomorrow
  14:00    Dentist
```

To include duration, source, calendar, location, and a video-call indicator:

```bash
macos-calendar-tui --details
```

To look ahead 14 days instead of the default 60:

```bash
macos-calendar-tui --fetch-days 14
```

## Select Calendars

List every event calendar that EventKit exposes:

```bash
macos-calendar-tui --list-calendars
```

Each tab-separated row contains:

```text
calendar title    stable calendar identifier    source title
```

Filter by exact calendar ID or title. If no exact match exists, the command
accepts one unique, case-insensitive substring match across calendar ID, title,
and source.

```bash
# Exact title
macos-calendar-tui --calendar Work

# Multiple filters, comma-separated or repeated
macos-calendar-tui --calendar Personal,Work
macos-calendar-tui --calendar Personal --calendar Work

# Stable identifier from --list-calendars
macos-calendar-tui --calendar 7D8E5A12-EXACT-CALENDAR-ID
```

Ambiguous filters fail with matching calendar labels instead of silently showing
an unexpected mix of calendars.

## Interactive TUI

Use `--tui` for a Google Calendar-inspired, read-only week view on a desktop
terminal. On constrained terminals it retains the compact agenda view.

```bash
macos-calendar-tui --tui
macos-calendar-tui --calendar Work --details --tui
```

| Key | Action |
| --- | --- |
| `q` | Quit |
| Tab/Shift-Tab | Select next/previous event without moving the mini-month cursor; the selected card has a contrasting rule below it |
| `f` | Cycle Header, Month, and Grid focus; the focused region has an accent border |
| Header focus: Left/Right or `h`/`l` | Move one fetched week backward or forward |
| Month focus: arrows or `h`/`j`/`k`/`l` | Move the selected day by one day or one week |
| Grid focus: Up/Down or `j`/`k` | Scroll the week time grid |
| `t` or Home | Return to today's fetched week |
| Enter | Reveal or dismiss selected-event details |
| Left-click a timed event | Select it and open its details |
| `[` or `]` | Move the mini-month and select its first visible week |
| `s` | Open or close settings; `d` toggles event detail text there |
| `r` | Refresh EventKit sources, then re-query the selected EventKit or explicit ICS source |
| `?` | Open or close the command cheatsheet |
| Esc | Dismiss the settings or event-details dialog; otherwise shows a quit hint |

In the compact agenda fallback, `m`, Space, or Down reveals more appointments
and `0` or Home returns to the first page.

TUI refresh is explicit and read-only: it asks EventKit to refresh remote sources
when needed, then repeats the bounded query. It does not create a background sync
loop or change calendar data.

## Colors and Themes

The default stdout mode uses ANSI colors to distinguish common event types.
`--details` never exposes raw terminal sequences from calendar data.

```bash
macos-calendar-tui --theme default
macos-calendar-tui --theme evangelion
macos-calendar-tui --theme nerv
macos-calendar-tui --no-color
NO_COLOR=1 macos-calendar-tui
```

`TCLOCK_WIDGET_THEME` supplies the default theme when it is set to `default`,
`evangelion`, or `nerv`; an explicit `--theme` always wins. `--no-color` and
`NO_COLOR` affect plain stdout only. The TUI retains its selected color palette.

## Private ICS Sources

Use `--ics` to fetch explicit private iCalendar feeds instead of EventKit:

```bash
macos-calendar-tui --ics 'https://calendar.example.invalid/private.ics'
macos-calendar-tui \
  --ics 'https://example.invalid/personal.ics' \
  --ics 'https://example.invalid/work.ics' \
  --tui
```

ICS mode skips EventKit entirely and never asks for Calendar permission. It
supports timed events, all-day events, and bounded RRULE/RDATE/EXDATE expansion.
Custom non-IANA `VTIMEZONE` definitions and modified recurring instances can
lose provider-specific fidelity.

An ICS URL is a bearer secret. Do not share it, commit it, put it in a shell
alias, or pass it through an environment that logs command lines. If a Google
Calendar secret iCal address leaks, reset it in Google Calendar settings.

`--ics` cannot be combined with `--calendar` or `--list-calendars`.

## Command Reference

```text
macos-calendar-tui [OPTIONS]
```

| Option | Description |
| --- | --- |
| `-c, --calendar <FILTER>` | Filter EventKit calendars. Repeat or comma-separate values. |
| `--list-calendars` | List EventKit event calendars and exit. |
| `--ics <URL>` | Fetch one private ICS source instead of EventKit. Repeat for multiple sources. |
| `--details` | Show duration, video indicator, source, calendar, and location when available. |
| `--tui` | Open the interactive screen-fitting terminal agenda. |
| `--theme <THEME>` | Select `default`, `evangelion`, or `nerv`. |
| `--no-color` | Disable ANSI colors in plain stdout output. |
| `--fetch-days <DAYS>` | Future lookahead window; defaults to 60 and clamps values below one to one. |
| `-h, --help` | Print help without accessing EventKit or requesting permission. |
| `-V, --version` | Print the application version. |

## Permissions and Troubleshooting

### Calendar access was denied

Grant access, then rerun the command:

```text
System Settings > Privacy & Security > Calendars
```

If the application does not appear in the list after an interrupted or stale
permission prompt, reset its TCC record and run `--list-calendars` again:

```bash
tccutil reset Calendars dev.akitaonrails.macos-calendar-tui
```

### No calendars are listed

Open Calendar.app and confirm at least one event calendar is enabled. Account
configuration and sync are managed by macOS, not this application.

### No upcoming appointments

The query succeeded but the selected calendars have no events in the configured
lookahead range. Increase `--fetch-days` or check the selected calendar filter.

### A video event is not marked

EventKit does not consistently expose provider-specific conference metadata.
The indicator is detected from standard event URLs, locations, and notes, so it
is intentionally best-effort.

## Privacy and Security

- EventKit remains the default source; macOS owns authentication and sync.
- The application performs one bounded read and exits. It does not poll or write
  to the calendar database.
- Calendar-provided titles, locations, source names, and errors are sanitized
  before terminal display.
- Private ICS URLs are never printed in application errors.
- See `docs/SECURITY.md` for the project security contract.

## Development

```bash
cargo fmt --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets
cargo audit
cargo package --locked
```

See [`docs/MANUAL_SMOKE_TEST.md`](docs/MANUAL_SMOKE_TEST.md) for the required
manual TCC/EventKit and ICS-isolation smoke checks. Test `--ics` only with a
private feed you are authorized to use.

The product, CLI, security, architecture, and delivery specifications live in
`docs/`. See [CONTRIBUTING.md](CONTRIBUTING.md) for pull request expectations,
[SECURITY.md](SECURITY.md) for vulnerability reporting, and
[CHANGELOG.md](CHANGELOG.md) for release notes.

## License

MIT. See [LICENSE](LICENSE).
