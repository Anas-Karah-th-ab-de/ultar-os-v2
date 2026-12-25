# ultar-check – the repository's quality gate

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-06 · checked against `main` 8faa4d00 (rule `dma`: branch `claude/project-thread-nf9tvo`) · Evidence: Linux (crate tests; `ultar-check all` ok on 2026-12-06 with rule `dma`)

## Purpose

`ultar-check` keeps the rules of the repository: which area may depend on which, where hardware paths, unsafe code
and user-visible text may stand, size limits, binary budgets and the brand rule. Violations that existed when a
rule was introduced are recorded in a baseline whose counts may only go down.

## Structure

| File | Content |
|---|---|
| `tools/ultar-check/` | crate: lib `ultar_check` + bin `ultar-check`; rules in `src/rules/` (`layers.rs`, `paths.rs`, `edition.rs`, `text.rs`, `size.rs`, `unsafe_code.rs`, `unwrap.rs`, `logical_layout.rs`, `linux_calls.rs`, `budget.rs`, `brand/`) |
| `tools/check-layers.toml` | the area table (an identical default is built in: `tools/ultar-check/defaults/check-layers.toml`); `server/` is excluded as the cloud side |
| `tools/check-baseline.toml` | the baseline (ratchet) |
| `tools/budgets.toml` | size budgets of release binaries (measured sizes plus about 50 % for the programs measured on 2026-11-22, targets for the others) |
| `.github/workflows/ci.yml` | fmt → `ultar-check` → clippy → tests → i18n; sets `ULTAR_LANG=en` for readable logs |

Dependencies: `toml 0.8`, `serde 1` (derive), `serde_json 1`. No `cargo`/shell calls, no unsafe, pure Rust.

### Command line

```
ultar-check [options] <command>...
commands: all | layers | paths | edition | text | size | unsafe | unwrap | logical-layout | linux-calls | budget | brand
          setting-keys | signs | lang-branch | effects | dma
          baseline   (prints a baseline for the current state as TOML)
options:  --root <dir>  --format text|json  --baseline <file>  --no-baseline  --target-dir <dir>
          --lang ar|en|de (or env ULTAR_LANG; default Arabic)  --help
```
Exit codes: 0 ok, 1 violations, 2 usage/config/I/O error (message on stderr).
Text output: `path:line: rule: detail`, warnings as `path:line: rule: warning: detail`, then `note: …` lines and a
summary line. JSON: `{passed, baselined, violations[], warnings[], notes[], summary}`; each finding has
`rule, path, line, key, args, detail` (`key` is language independent). Several rule names can be combined.

### Library API (`ultar_check`)

- `run(args, env_lang) -> RunResult { stdout, stderr, exit_code }` – whole CLI behaviour.
- `execute(&cli::Options) -> Result<report::Report, error::CheckError>`; `baseline_toml(&Options)`.
- `cli::{parse, Options, Command, Format}`, `rules::{Rule, Context, Outcome, run_rules}`,
  `finding::{Finding, Message, Severity}`, `baseline::Baseline`, `layers_config::LayersConfig`,
  `manifest::{parse_manifest, normalize, …}`, `scan::{SourceFile, Token, TokenKind, lexer::lex}`,
  `msg::{Key, Lang, render}` (all output text, ar/en/de, Arabic first), `error::{CheckError, ConfigIssue, UsageError}`.

## Behaviour and limits

### Rules

- **layers** – reads every `Cargo.toml` with the `toml` crate. Checks `[dependencies]`, `[dev-dependencies]`,
  `[build-dependencies]` and `[target.*.…]`, `path = …` entries and `workspace = true` entries resolved through the
  root `[workspace.dependencies]`. Table in `tools/check-layers.toml` (areas with prefix/rank/internal/unrestricted,
  `[[allow]]` from/to/crates). A crate outside every area, a dependency into a non-area folder and a path leaving
  the repository are violations. Default table: apps/external → `platform/ultar-ui`,
  `system/core/ultar-{bus,i18n,profile}`; platform → platform, system/core, `system/hal/ultar-hal`;
  services → system/core, `ultar-hal` (not each other); HAL → `ultar-hal`, system/core; core → core;
  drivers → drivers, `system/core/ultar-driverpkg`; kernel → kernel, `drivers/kernel/*`; tools → anything.
- **paths** – string literals containing `/sys/`, `/dev/`, `/proc/` outside `system/hal/`, `drivers/`, `kernel/`.
- **edition** – `Edition::…`, `ultar_profile::Edition` and `use ultar_profile::{… Edition …}` outside
  `system/core/ultar-profile/` and `system/core/ultar-init/`.
- **text** – literals with Arabic script or `äöüÄÖÜßẞ`. Exempt: tests, comments, `msg.rs` / `msg/` modules
  (the internal message tables) and `system/core/ultar-i18n/`.
- **size** – file > 600 lines (warning > 400), function > 60 lines (from `fn` to closing brace), struct > 15 fields
  (named and tuple). Applies to test code too.
- **unsafe** – outside `kernel/`, `drivers/`, `system/hal/`: always a violation. Inside: needs a comment containing
  `SAFETY:` on the same line or up to 3 lines above.
- **unwrap** – `.unwrap()`, `.expect(`, `panic!`, `todo!`, `unimplemented!` outside test code.
- **logical-layout** – in `platform/` and `apps/`: identifiers with a `left`/`right` word (snake and camel case),
  one finding per line, unless the line carries a comment containing `physical`.
- **linux-calls** – `Command::new("literal")`. Instead of a fixed tool list, every
  literal program counts except names starting with `ultar-`/`ultar_`; `tools/` and tests are exempt. Reason: a list
  always misses tools (mount, systemctl …). The baseline is the reduction list.
- **dma** – in `kernel/ultar-kern/src/drivers/` and `kernel/ultar-kern/src/svcdev/`: a path `mem::alloc_pages`,
  `mem::alloc_page`, `mem::alloc_page_kernel`, `mem::free_run` or `mem::free_page` outside test code, unless a
  comment with `NOT-DMA:` starts at most 3 lines above. Device memory comes from `iommu::dma_alloc` and goes back
  through `iommu::dma_free` (out of the device's IOMMU domain before the allocator gets it); a raw page handed to a
  device lies outside its domain, a raw free leaves the pages reachable by the device. No baseline entries
  (2026-12-06: the e1000 driver freed its rings this way – fixed; two justified CPU-only pages).
  Driver model: `docs/integration/treiber-sicherheit.md`.
- **budget** – `tools/budgets.toml` (`[binaries] name = max_bytes`), looks in `<target>/release/` and
  `<target>/<triple>/release/`. Missing table or unbuilt binary → note, not a failure.
- **brand** – the product and company identity comes from `system/core/ultar-brand` only (`docs/BRAND.md`).
  Violations: a string literal outside that crate (tests excepted) that spells the product name, the company
  name, the developer's name, the website or a mail address at the company's host (hosts below it such as
  `ultar.code-craft.tech` are services, not the brand); brand catalogs (`system/core/ultar-brand/locales/{ar,en,de}.ftl`)
  with different keys, a missing language or an Arabic text without Arabic letters; a `brand.*` key in another
  catalog, a fact key (`brand.product` …) written into any catalog, `system.name`/`system.vendor` differing from
  the facts, a name spelled with other capitals in any `*.ftl`; `rootfs/etc/os-release` differing from
  `ultar_brand::release::OS_RELEASE`; an `authors` entry of a manifest other than the brand's; a mail address
  other than the public contact in scripts, configuration and documents; the `mark` entry of the `ultar-ui` icon
  table differing from `ultar_brand::mark::PATH` or mirrored. Legacy literals are in the baseline.
- **text** (addition) – the pieces of one `concat!(…)` are one text and count once; `system/core/ultar-brand/`
  is exempt (it holds the names in Arabic script).

Test code = `#[cfg(test)]` / `#[test]` / `#[…::test]` items, `#![cfg(test)]` files, paths with `tests/` or
`benches/`, files named `tests.rs`, `*_test.rs`, `*_tests.rs`.
Skipped directories: `target`, `vendor`, `node_modules`, hidden ones.

### Baseline (ratchet)

`tools/check-baseline.toml`: `[[entry]] rule = "…" path = "…" count = N`. Per rule + path: passes while the count
is ≤ N; above N every finding of that group is listed plus a note. Notes also say when an entry can be lowered or
removed. Warnings are never baselined. Unknown rule or duplicate entry → exit 2. For `budget` the path is the
binary name.

### Limits

- Default output language is Arabic.
- Heuristic limits: Arabic written only as `\u{…}` escapes is not seen by `text`; macros that generate
  `unwrap` calls are not expanded; a `SAFETY:` comment trailing the previous statement within 3 lines also
  justifies the next `unsafe`; `Command::new(variable)` is not counted; function length inside macro bodies is
  measured like normal code; renamed dependencies are matched by their manifest key only.
- Exempt lists of the source rules (HAL prefixes, `msg` modules, i18n crate, own program prefixes) are constants in
  `src/rules/*.rs`, only the layer table is configurable.
- Clippy and tests of the workflow cover the workspace; crates outside it (kernel, server) are not covered. No QEMU
  boot, screenshot comparison or kernel test stage in the workflow (those run from `tools/kern-test/ci.sh`).
- Whether the GitHub workflow runs on a runner: unchecked.

## Verification

- `tools/ultar-check/tests/`: `layers.rs`, `scanner_rules.rs`, `code_rules.rs`, `cli.rs`, `brand.rs`, plus unit tests.
  Every rule has positive, negative and baseline-ratchet tests on fixture trees in temp dirs; scanner edge cases
  (paths in comments, nested block comments, raw strings with hashes, byte/C strings, escapes, lifetimes vs. char
  literals, multi-line literals) are covered; the binary is tested for exit codes, JSON and the three languages.
  One test runs all rules on this crate's own sources (it passes its own gate).
- Not run again on 2026-12-05.

## Open

- see OFFEN-PLAN 1.1a – `cargo test --workspace` as a step of the CI.
