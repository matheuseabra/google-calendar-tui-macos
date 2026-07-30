# Product Specification

## Problem

People with Google, iCloud, Exchange, CalDAV, subscribed, or local calendars on
macOS need a quiet terminal agenda without managing a separate OAuth client or
background synchronization process.

## User Promise

Run one command and see upcoming appointments from the calendars already visible
to macOS Calendar. The application is read-only, performs one bounded query, and
does not retain credentials or event data. In `--tui`, the user can explicitly
re-query the same bounded range without restarting.

## Supported Platform

- macOS 14 Sonoma or newer.
- Apple Silicon and Intel release artifacts.
- A signed-in macOS user session able to grant Calendar access.

## Primary Flows

| Flow | Outcome |
| --- | --- |
| First calendar run | macOS asks for Calendar permission, then the week calendar renders. |
| List calendars | User sees calendar ID, calendar title, and source title to construct a filter. |
| Filter calendars | User sees only uniquely selected calendars. |
| Use details | User sees duration, source, calendar, and location when supplied. |
| Use calendar | User sees a Google Calendar-inspired, read-only week view. Small terminals show a resize message. |
| Refresh TUI | User presses `r` to re-query the original EventKit or explicit ICS source and sees a success or failure notification. |
| Use ICS | User supplies explicit private feeds without invoking EventKit. |

## Non-Goals

- Creating, editing, deleting, accepting, or declining events.
- Account setup, account reconciliation, token handling, or sync configuration.
- A GUI, daemon, notification service, background synchronization loop, or live event updates.
- Exact reproduction of Google-only metadata absent from EventKit.
- Google Calendar branding, write controls, attendee search, or booking-page
  workflows in the terminal UI.

## Success Criteria

- A user with a Google account configured in Calendar.app can read the same
  upcoming calendar events through the terminal after granting permission.
- The normal agenda path uses no network request from this application.
- `--ics` remains usable without granting Calendar permission.
- Permission denial is understandable and recoverable without exposing internal
  Objective-C or TCC details.
- The week-view TUI is navigable entirely by keyboard and clearly requests a
  larger terminal when a week grid is not readable. See
  `docs/TUI_WEEK_VIEW.md`.
