# Contributing

Thanks for improving macos-calendar-tui. This project is a read-only macOS 14+
terminal agenda; changes must not add calendar writes, OAuth, background sync, or
logging of private ICS URLs.

## Local Setup

Install Rust 1.88 or newer, then run:

```bash
cargo build --locked
cargo run -- --help
```

`--help` must not prompt for Calendar access. EventKit behavior requires a
signed-in macOS desktop session and is covered by the manual smoke test.

## Before Opening A Pull Request

Run the automated quality gate:

```bash
cargo fmt --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets
cargo audit
cargo package --locked
```

For changes to EventKit, ICS handling, or the TUI, follow the relevant checks in
[`docs/MANUAL_SMOKE_TEST.md`](docs/MANUAL_SMOKE_TEST.md). Never put a private ICS
URL in a commit, test fixture, screenshot, terminal capture, or issue.

## Pull Requests

- Keep changes focused and preserve the documented CLI and read-only data model.
- Add focused tests for parsing, filtering, sanitization, ordering, deduplication,
  or TUI layout and navigation changes.
- Update `CHANGELOG.md` under `Unreleased` for user-visible changes.
- Update the relevant document in `docs/` when changing product, CLI, security,
  architecture, or release behavior.
