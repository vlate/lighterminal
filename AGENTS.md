# Agent Instructions

## Repository overview

Winc is a Rust 2024 desktop editor built from a Cargo workspace. The executable in
`crates/winc` only enters `winc-app`; keep application implementation in the owning crate
instead of growing the entry-point crate.

Read [README.md](README.md) for product and platform behavior and
[.github/CONTRIBUTING.md](.github/CONTRIBUTING.md) for the repository workflow. Use
`Cargo.toml` as the source of truth for workspace dependencies and lint policy.

### Crate responsibilities

- `winc-core`: text storage, editing, undo, and diffing.
- `winc-syntax`: syntax highlighting and language definitions.
- `winc-search`: project search and ignore filtering.
- `winc-lsp`: LSP client, lifecycle, protocol types, and diagnostics.
- `winc-editor`: documents, file tree, Git, and formatting state.
- `winc-emoji`: emoji metadata and lookup.
- `winc-vim`: Vim parsing and evaluation independent of UI.
- `winc-backend`: local and remote file-system operations.
- `winc-server`: remote SSH host server.
- `winc-watch`: machine-hosted folder watching.
- `winc-preview`: image, SVG, Markdown, PDF, Office, and spreadsheet previews.
- `winc-typeset`: Markdown preview layout.
- `winc-pty`: terminal emulation and pseudo-terminal helper.
- `winc-config`: configuration and persistent state.
- `winc-i18n`: Fluent interface strings.
- `winc-version`: product version from `VERSION`.
- `winc-app`: windows, events, and application views.
- `winc`: executable entry point.
- `xtask`: development automation and release helpers.

Put logic in the crate that owns it. Keep platform-specific behavior behind existing platform
modules and feature gates.

## Working before editing

- Start changes from `dev`, not `main`.
- Search for existing issues and pull requests before proposing or implementing a change.
  A normal contribution should resolve a linked issue.
- Inspect the immediate module and nearby tests before editing. Follow the surrounding API,
  naming, ownership, and platform patterns.
- Preserve unrelated working-tree changes. Do not revert or rewrite files outside the task.
- Keep pull requests and changes focused; do not mix unrelated refactoring or formatting.
- For a new feature, rendering change, module, or large change, discuss it in an issue before
  implementation.
- Report security problems privately according to `.github/SECURITY.md`, never in a public issue.

## Implementation rules

- Write Rust in edition 2024. `rust-toolchain.toml` pins Rust 1.99.1 and installs rustfmt and
  clippy.
- The workspace denies `unsafe_code`. Do not introduce it; if existing platform code already
  requires it, preserve the existing pattern and add the required `SAFETY` documentation.
- Preserve public API documentation and rustdoc links. Public items require documentation.
  Document `Result` returns, panics, and unsafe behavior according to the workspace lints.
- Use existing platform modules for Windows, macOS, Linux, SSH, and WSL behavior. Do not scatter
  platform conditionals through unrelated logic.
- Avoid dependencies unless clearly necessary. Winc prioritizes startup speed and binary size,
  and startup, memory, and scrolling regressions are not acceptable.
- Interface text belongs in `crates/winc-i18n/locales/en-US` and
  `crates/winc-i18n/locales/zh-CN`. Add corresponding English and Simplified Chinese entries.
- Preserve line endings: many syntax snapshots and tests compare LF even on Windows.
- Comments and documentation should be formal and neutral, wrapped near 100 columns in source.
  Explain behavior and why, not change history.
- Use `cargo fmt` to format Rust. Keep code formatted by `rustfmt.toml`.
- Do not alter license notices or third-party attribution. Changes that add or update
  third-party components may require corresponding updates to `NOTICE` and `LICENSE`.

## Testing rules

Tests should guard high-value behavior: data loss, writes to wrong targets, state corruption,
and real regressions. Do not add low-value tests for unlikely regressions, harmless failures,
appearance-only details, or slow behavior. Keep feature tests to the smallest focused set,
normally one or two. Remove throwaway tests and tests made obsolete by a change.

Use existing test locations and fixtures. Prefer crate-level unit tests and integration tests
over new standalone harnesses.

## Validation

For a focused change, run the smallest relevant test command first. Before a pull request, run
the full local checks used by the repository:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo xtask test --all
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

On macOS or Linux, `cargo xtask test` tests crates changed since `HEAD`;
`cargo xtask test --all` tests the whole workspace. Pass additional cargo test arguments after
`--` when needed.

On Windows, CI and the workspace test command are:

```powershell
cargo test --workspace --locked --no-fail-fast
```

When a change can affect startup time, memory use, or scrolling, run:

```bash
cargo xtask bench
```

and report the measured result. For syntax grammar changes, use `cargo xtask syntax --check`;
use `--bless` only after verifying the snapshot update is intentional.

## Commits and pull requests

- Open pull requests against `dev`, never directly against `main`.
- Every pull request title must use `type: subject` and the pull request description must link
  the resolved issue, for example `Fixes #123`, or it becomes a draft.
- Allowed types are `build`, `chore`, `ci`, `docs`, `feat`, `fix`, `perf`, `refactor`, `revert`,
  `style`, and `test`.
- Subjects are imperative, ASCII-only, and contain no scope in parentheses. Commit subjects and
  pull request titles follow the same rule. Use lowercase `type`.
- Wrap commit body lines at 72 columns. Pull request bodies follow the repository template and
  include verification commands and platform results.
- CI requires formatting, clippy, tests, documentation, the commit/title format, and the CLA.
- For visible UI changes, include before-and-after screenshots; do not add appearance snapshots
  as tests.
