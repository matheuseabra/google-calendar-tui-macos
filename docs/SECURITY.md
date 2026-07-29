# Security and Privacy Specification

## Data Classification

| Data | Classification | Handling |
| --- | --- | --- |
| Event titles, locations, notes, URLs, source names | Private user data and untrusted display text | Keep in process only; sanitize before display or error interpolation. |
| EventKit authorization | OS-managed permission | Request only for EventKit actions; never persist a parallel state. |
| ICS URLs | Bearer secrets | Never print, log, fixture, or include in error messages. |
| ICS event payloads | Private user data and untrusted input | Parse defensively and retain only until process exit. |

## Permission Policy

- The executable declares `NSCalendarsFullAccessUsageDescription` with a concise
  explanation that it reads calendars to render an agenda.
- Permission is not requested while parsing arguments, printing `--help`, or
  validating mutually exclusive flags.
- Denial/restriction errors provide a Settings path and do not loop or retry
  permission prompts.
- No Calendar write APIs may be imported or called by production code.

## Display Safety

- Strip ANSI, OSC, bidi controls, and unsafe whitespace from all provider text.
- Bound external API/error text before reporting it.
- Do not add shell commands, URLs, or terminal hyperlinks from event data to
  output without explicit escaping and a documented user-facing feature.

## Dependency Policy

- Prefer the narrow `objc2-event-kit` stack over a general EventKit CRUD/MCP
  dependency.
- Keep `cargo audit` in CI and update `Cargo.lock` with each dependency change.
- Remove obsolete Google, D-Bus, and HTTP dependencies once the EventKit path
  is operational.
