
# Roadmap

This roadmap is intentionally vertically sliced: each milestone leaves a
coherent, reviewable state rather than accumulating a long-lived broken branch.

## Milestone 0: Product Contract

- [x] Create the macOS-only product decision record in `PLAN.md`.
- [x] Define architecture, CLI, product, security, and agent guidance.
- [x] Confirm the product rename, macOS 14+ floor, and breaking removal of Linux support.

## Milestone 1: Neutral Core

- [x] Rename Cargo package and executable to `macos-calendar-tui`.
- [x] Move provider-neutral event model, sanitization, sort, dedupe, and category behavior into `calendar.rs`.
- [x] Preserve and adapt unit tests for the neutral core.
- [x] Remove GOA-specific names from shared display metadata.
- [x] Verify formatting, Clippy, and unit tests before adding native access.

## Milestone 2: EventKit Discovery Slice

- [x] Add macOS EventKit and Foundation bindings.
- [x] Add embedded Calendar usage-description metadata.
- [x] Implement authorization-status diagnostics without requesting permission during help or invalid CLI parsing.
- [x] Implement `--list-calendars` using EventKit IDs, titles, and source titles.
- [x] Implement `--calendar` resolution with exact-first and ambiguity-safe behavior.
- [x] Manually verify EventKit access and calendar listing on macOS.

## Milestone 3: EventKit Agenda Slice

- [x] Implement bounded EventKit range predicates from now through `--fetch-days`.
- [x] Convert EventKit events into normalized `CalendarEvent` records.
- [x] Preserve timed/all-day events, locations, source/calendar metadata, and safe meeting-link detection.
- [x] Feed EventKit results through existing dedupe, stdout, and TUI paths.
- [x] Add pure conversion/filter tests.
- [ ] Manually verify stdout, details, and TUI output.

## Milestone 4: ICS and CLI Completion

- [x] Retain ICS mode and change its conflicts to EventKit CLI options.
- [x] Remove `--account`, `--list-accounts`, `--all-calendars`, and pagination-limit options.
- [x] Update help text, empty states, and permission errors.
- [ ] Verify ICS mode does not initialize EventKit or prompt for Calendar permission in a macOS session.

## Milestone 5: Remove Linux/GOA

- [x] Delete D-Bus, Google REST, GOA discovery, and token code.
- [x] Remove obsolete Cargo dependencies and Linux/AUR packaging.
- [x] Update README and screenshots to describe macOS Calendar sources.
- [x] Verify a clean build does not include Google API or D-Bus dependencies.

## Milestone 6: Release Readiness

- [x] Replace Linux CI/release jobs with macOS quality checks and universal artifact builds.
- [x] Validate a local binary contains the embedded Calendar usage description.
- [x] Run format, Clippy, tests, audit, and package checks.
- [ ] Run a documented manual TCC/EventKit smoke test on a real macOS session.
- [x] Prepare Homebrew-compatible installation instructions without publishing a tap.

## Milestone 7: Ratatui Week Calendar

- [x] Add pure calendar-window, timed placement, all-day layout, overlap-lane,
  clipping, and responsive-breakpoint helpers with unit tests.
- [x] Render a Google Calendar-inspired Ratatui week grid with a header, mini
  month, calendar legend, all-day lane, time gutter, and seven day columns.
- [x] Add deterministic calendar colors, timed/all-day event blocks, overlap
  indicators, and a bounded current-time rule without inferring provider-only
  metadata.
- [x] Add keyboard focus, event selection, bounded week/time navigation, and
  resize-safe state while preserving one-shot data acquisition.
- [x] Retain the agenda and tiny-terminal fallbacks for constrained terminals.
- [x] Add bounded week/month navigation, settings dialog, and an explicit
  user-triggered source refresh with a visual notification.
- [ ] Manually verify the layout, keyboard flow, contrast, and terminal cleanup
  in macOS Terminal and one additional terminal emulator.
