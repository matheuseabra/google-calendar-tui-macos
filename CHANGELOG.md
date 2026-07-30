# Changelog

All notable changes to this project are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
this project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.1] - 2026-07-30

### Changed

- Made the interactive week calendar the only event view and removed the agenda
  fallback from production builds.

## [0.2.0] - 2026-07-29

### Added

- Added a read-only macOS EventKit source, universal macOS release artifact, and
  interactive week-view TUI.

### Changed

- Improved week-view selection, event spacing, refresh behavior, and event
  detail presentation.

## [0.1.6] - 2026-07-11

### Added

- Added `TCLOCK_WIDGET_THEME` as a fallback for the selected color theme.

## [0.1.5] - 2026-07-11

### Added

- Added private ICS source support and selectable calendar color themes.

### Changed

- Expanded CLI documentation and release validation.

## [0.1.4] - 2026-06-07

### Added

- Added ANSI color to the stdout agenda.

## [0.1.3] - 2026-06-07

### Changed

- Hardened calendar fetching and release checks.

## [0.1.2] - 2026-06-07

### Changed

- Limited the default future fetch horizon.

## [0.1.1] - 2026-06-07

### Added

- Added the default stdout agenda mode.

## [0.1.0] - 2026-06-07

### Added

- Initial release of the terminal calendar agenda.
