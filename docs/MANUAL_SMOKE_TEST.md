# Manual macOS Smoke Test

Run these checks from a signed-in macOS 14+ desktop session. They require a real
Calendar store and are intentionally excluded from the automated test suite.

## EventKit And TCC

1. Build the application with `cargo build --locked`.
2. Reset the development binary's Calendar decision with `tccutil reset Calendars dev.akitaonrails.macos-calendar-tui` when a fresh prompt is required.
3. Run `cargo run -- --help`; it must exit without a Calendar prompt.
4. Run `cargo run -- --list-calendars`; approve the Calendar prompt if macOS shows it, and confirm each row contains a title, stable identifier, and source title.
5. Copy one exact calendar identifier, then run `cargo run -- --calendar '<identifier>' --details`. Confirm the output contains only that calendar and that available duration, source, calendar, and location details are readable.
6. Run `cargo run -- --tui`, confirm the initial agenda fits the terminal, then verify `m`, Space, Down, `0`, Home, `q`, and Escape perform their documented navigation actions.
7. Deny Calendar permission after another `tccutil reset` and run `cargo run -- --list-calendars`. Confirm the error directs the user to System Settings > Privacy & Security > Calendars without Objective-C or TCC internals.

## ICS Isolation

1. Reset Calendar permission with `tccutil reset Calendars dev.akitaonrails.macos-calendar-tui`.
2. Run `cargo run -- --ics "$ICS_URL" --fetch-days 1`, where `ICS_URL` is an authorized test feed held outside shell history, source control, and logs.
3. Confirm the feed succeeds or reports an ICS-only error, but macOS never displays a Calendar permission prompt.
4. Run `cargo run -- --list-calendars` afterward. It should be the first command in this sequence that can request Calendar access.

Do not record an ICS URL in test output, screenshots, issue reports, or fixtures.
