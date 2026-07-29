# macOS EventKit Refactor Plan

## Goal

Turn this project into a macOS-native, read-only terminal agenda that reads the
Calendars configured in the user's macOS Calendar database through EventKit.
The product will no longer depend on GNOME Online Accounts, D-Bus, or direct
Google Calendar REST access.

## Product Decisions

- **Product name:** `macos-calendar-tui`. The current name would be inaccurate
  because macOS Calendar exposes iCloud, Google, Exchange, CalDAV, subscribed,
  and local calendars.
- **Platform:** macOS 14 (Sonoma) and newer only. This avoids maintaining
  obsolete EventKit permission API fallbacks and matches a current supported
  Apple platform baseline.
- **Access model:** EventKit only. The user configures Google or other accounts
  once in Calendar.app/System Settings; this app consumes the synchronized local
  calendar store. It owns no OAuth client, token cache, or account credentials.
- **Privacy posture:** read-only. The app requests full calendar read access
  once through macOS TCC, fetches once at startup, renders, and exits.
- **Calendar scope:** all EventKit event calendars are shown by default, except
  calendars that cannot contribute event data. `--calendar` filters by exact
  identifier/name first and a unique case-insensitive substring second.
- **Account terminology:** replace the GOA account concept with EventKit
  `source` and `calendar` metadata. `--details` reports both.
- **ICS support:** retain `--ics` as an explicit portable/private source. It
  remains mutually exclusive with EventKit-only filter/list options.
- **Distribution:** ship universal macOS artifacts for Apple Silicon and Intel.
  Embed a Calendar usage description in the executable so macOS can display a
  meaningful TCC consent prompt. Signing/notarization is out of scope for the
  first source/release refactor but the artifact layout must not prevent it.

## Architecture

Keep rendering separate from source acquisition:

```text
CLI -> source selection -> EventKit adapter or ICS adapter -> CalendarEvent
    -> normalize/dedupe/sort -> stdout renderer or Ratatui UI
```

### 1. Rename the product surface

- Rename the Cargo package, binary, command help, documentation, release names,
  and package metadata to `macos-calendar-tui`.
- Replace Linux/AUR packaging with Homebrew-oriented install instructions and
  universal release tarballs.
- Remove `zbus`, `zvariant`, `urlencoding`, and the Google API transport
  implementation. Retain `reqwest` for explicit ICS source fetching.

### 2. Extract shared event behavior

- Move `CalendarEvent`, event classification, text sanitization, dedupe,
  sorting, and time conversion helpers out of the GOA-specific module into a
  provider-neutral `calendar` module.
- Preserve current display and UI contracts so `display.rs` and `ui.rs` need
  only metadata-label adjustments.
- Keep pure transformations covered by existing unit tests without requiring a
  live calendar store.

### 3. Add a narrow EventKit provider

- Add `src/eventkit.rs`, implemented with `objc2-event-kit` plus the necessary
  Foundation bindings. Do not adopt a CRUD/MCP wrapper for this read-only app.
- Initialize `EKEventStore`, check authorization, and call the current full
  calendar-access request API when consent has not been decided.
- Enumerate EventKit event calendars for `--list-calendars`, including stable
  calendar IDs, calendar titles, and source titles.
- Create an EventKit date-range predicate from now through `--fetch-days`,
  retrieve matching events, and map them to `CalendarEvent`.
- Preserve timed/all-day semantics, title, start/end, location, calendar name,
  source name, stable calendar ID, and availability/status where EventKit
  provides them.
- Detect video meetings using EventKit's URL, location, and notes fields.
  Treat Google-only `eventType` and conference metadata as unavailable rather
  than fabricating them.
- Surface TCC denial, restricted access, and unavailable stores with actionable
  errors that point to System Settings > Privacy & Security > Calendars.

### 4. Redesign the CLI source options

- Replace `--account` with repeatable/comma-separated `--calendar`.
- Replace `--list-accounts` with `--list-calendars`.
- Remove `--all-calendars`; it has a Google selection-state meaning EventKit
  cannot represent reliably.
- Keep `--ics`, `--details`, `--tui`, theme options, `--fetch-days`, and
  `--max-results-per-calendar` only where meaningful. Since EventKit returns a
  range query rather than Google API pages, remove
  `--max-results-per-calendar`.
- Ensure `--ics` conflicts with `--calendar` and `--list-calendars`.

### 5. Make macOS consent packaging testable

- Add an `Info.plist` with `NSCalendarsFullAccessUsageDescription` describing
  the read-only agenda use case.
- Embed that plist into the macOS executable using the supported Mach-O linker
  section mechanism, and assert its presence in a release artifact check.
- Keep the user-facing authorization request explicit and avoid any permission
  prompt during `--help` or argument validation.

### 6. Update CI and releases

- Run format, Clippy, tests, audit, and package checks on macOS.
- Build and test `aarch64-apple-darwin` on an Apple Silicon runner and
  `x86_64-apple-darwin` on an Intel macOS runner or a validated cross-build
  path.
- Publish `macos-calendar-tui-macos-universal.tar.gz`, containing the universal
  executable, `README.md`, and license.
- Update install documentation for `cargo install`, manual release install, and
  eventual Homebrew formula use. Do not publish a tap/formula in this refactor.

## Compatibility and Migration

- This is intentionally a breaking product migration: Linux and GNOME support
  are removed, and the binary/CLI names change.
- Existing ICS invocations remain structurally compatible except for the binary
  rename.
- Existing GoA account filters do not migrate automatically; users select their
  synced macOS calendars using `--list-calendars` and `--calendar`.
- Google-only category hints may degrade gracefully when EventKit lacks the
  original API field. All-day, title, location, and meeting-link presentation
  remain available.

## Validation Gates

1. `cargo fmt --check`
2. `cargo clippy --locked --all-targets --all-features -- -D warnings`
3. `cargo test --locked --all-targets`
4. `cargo audit`
5. `cargo package --locked`
6. On a macOS user session: run `--list-calendars`, approve Calendar access,
   verify Google/iCloud calendar metadata, then verify stdout and `--tui` for a
   bounded date range.
7. Inspect the built executable to verify the embedded usage description is
   present before release.

## Delivery Sequence

1. Establish the neutral event model and rename the product surface.
2. Implement EventKit authorization, calendar listing, and date-range fetch.
3. Rewire the CLI and preserve ICS mode.
4. Remove GOA/Linux dependencies and update packaging/docs/CI.
5. Run automated checks and a manual TCC/EventKit smoke test.
