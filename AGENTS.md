# AGENTS.md

## Product Contract

- `macos-calendar-tui` is a macOS 14+ read-only terminal agenda.
- Calendar data comes from the user's local EventKit store, which macOS syncs
  from configured Calendar accounts. The application must not own OAuth tokens,
  make Google Calendar REST calls, or use D-Bus.
- The application fetches once, renders once, and exits. It never creates,
  changes, or deletes events or calendars.
- `--ics` remains an explicit alternative source. ICS URLs are bearer secrets:
  never print, log, snapshot, or include them in test fixtures.

## Repository Shape

- Single Rust 2024 binary crate; entrypoint: `src/main.rs`.
- `src/calendar.rs`: provider-neutral event model, text sanitization, event
  category mapping, ordering, and deduplication.
- `src/eventkit.rs`: macOS EventKit authorization, calendar discovery, and
  event query adapter. Keep Objective-C interop isolated here.
- `src/ics.rs`: private ICS fetch/parse adapter.
- `src/display.rs` and `src/ui.rs`: stdout and Ratatui presentation only.
- Design specifications live in `docs/`; consult `docs/ARCHITECTURE.md`,
  `docs/CLI.md`, `docs/PRODUCT.md`, `docs/SECURITY.md`, and `docs/ROADMAP.md`
  before changing their respective concerns.

## Non-Negotiable Behavior

- Calendar strings are untrusted input. Sanitize terminal controls, bidi marks,
  and disruptive whitespace before rendering or including values in errors.
- Calendar filtering resolves exact ID/name matches first, then only a unique
  case-insensitive substring. Ambiguous filters must fail with safe candidate
  labels.
- EventKit access must be requested only for an action that needs it; `--help`
  and invalid CLI validation must never open a TCC prompt.
- Treat an EventKit denial or restriction as an actionable user error pointing
  to System Settings > Privacy & Security > Calendars.
- Keep the current stdout `NO_COLOR` contract and terminal-fitting TUI pagination
  behavior.
- Do not infer Google-only fields that EventKit does not expose. Preserve data
  fidelity over cosmetic classification.

## Verification

- Automated gate: `cargo fmt --check`, `cargo clippy --locked --all-targets
  --all-features -- -D warnings`, `cargo test --locked --all-targets`,
  `cargo audit`, then `cargo package --locked`.
- Focused pure tests should accompany changes to parsing, filtering,
  sanitization, sorting, dedupe, or CLI validation.
- EventKit requires a manual macOS session smoke check: `--list-calendars`,
  permission approval, filtered stdout, `--details`, and `--tui`.
- Do not make live-calendar tests part of the default test suite. They require
  user data and TCC consent.

## Release Constraints

- Release tags use `vX.Y.Z` and must match `Cargo.toml`.
- Ship a universal macOS artifact and retain an explicit binary `Info.plist`
  with `NSCalendarsFullAccessUsageDescription`.
- Ensure the release pipeline validates the embedded usage description before
  publishing.
