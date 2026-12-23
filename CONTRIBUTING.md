# Contributing to Doctrack

## Repository layout

```text
doctrack/
├── .doctrack/                    # Self-tracked Obsidian knowledge graph vault
├── .agents/skills/               # Project skills: symlinked `doctrack` and bundled `unslop`
├── crates/
│   ├── dt-index/                 # Vault parser, tree-sitter symbols, tiered matching, cache, validator
│   ├── dt-cli/                   # `doctrack` CLI: queries, moves, hooks, migrate, reconcile, resolve, obsidian
│   ├── dt-lsp/                   # `doctrack-lsp` language server for editors
│   └── dt-watch/                 # Debounced file watcher driving incremental index updates
├── editors/
│   ├── vscode/                   # Client extension for VS Code, Cursor, Antigravity, and Windsurf
│   └── zed/                      # WebAssembly extension for Zed
├── skills/doctrack/
│   ├── SKILL.md                  # Agent Skill entrypoint (agentskills.io standard)
│   └── references/               # Templates, writing rules, init, reconcile, resolve, migrations, hooks
├── eval/                         # Pinned-fixture regression checks and agent evals
├── scripts/
│   ├── evaluate_vault.py         # Standalone vault coverage and graph-density scorer
│   └── install.mjs               # Zero-dependency `npx github:Imminent-Latency/doctrack` installer
├── install.sh                    # POSIX single-command installer
├── install.ps1                   # Windows PowerShell single-command installer
├── package.json                  # `npx` installer manifest
├── benchmarks/                   # Recorded benchmark snapshots
├── docs/
│   ├── LOCAL_VIEWER_AND_NESTED_VAULTS.md  # Design spec for #30 dt-ui and #31 nested vaults
│   └── ANALYSIS.md               # Earlier architecture audit and open backlog
├── AGENTS.md                     # Agent instructions (`CLAUDE.md` points to `@AGENTS.md`)
├── .envrc                        # Optional direnv config for local binaries and DOCTRACK_ROOT
└── .github/workflows/
    ├── ci.yml                    # Rust, editor extensions, vault evaluator, and cue2code regression jobs
    └── release.yml               # Multi-platform archives, checksums, and GitHub Release on `v*` tags
```

See `.doctrack/_project.md` for the file-to-component registry and symbol map.

## Architecture

**The skill.** `skills/doctrack/SKILL.md` and `skills/doctrack/references/` define the note types, frontmatter link properties, tag taxonomy, Mermaid rules, and prose writing rules. Coding agents read and edit `.doctrack/` with file tools and run `doctrack` for indexing, validation, backlink-safe moves, conflict resolution, and refresh plans.

**The Rust workspace.** Four crates build and serve a bidirectional index between source symbols and vault notes through `doctrack` in `dt-cli` and `doctrack-lsp` in `dt-lsp`. `dt-cli` and `dt-watch` depend on `dt-index`, and `dt-lsp` depends on `dt-index` and `dt-watch`. Keep `dt-index` independent of CLI flags, agent hooks, and LSP types.

### How linking works

`Index::build` runs four phases. First it walks the project to build a file lookup table. Next it parses every vault note. Then it extracts tree-sitter symbols from parseable source files. It reads and writes the mtime-and-size cache in `.doctrack/.cache/`. Finally it links notes to symbols across three `MatchConfidence` tiers:

| Tier | Confidence | Source |
|------|-----------|--------|
| 1 | `Exact` | A file path in frontmatter `files:`, a File Registry row, or an inline backtick path that resolves to a tracked file. |
| 2 | `Strong` | An inline backtick identifier that matches a parsed symbol name. |
| 3 | `Fuzzy` | Note-title similarity to a file name when the note has no `Exact` link. |

`Fuzzy` links are hints, not verified documentation. Any code that reports coverage, `impact`, or undocumented files as fact must filter out `Fuzzy` links with `MatchConfidence::is_verified()` or `Index::verified_docs_for_symbol`.

## Rust workspace and self-tracked vault

Run `direnv allow` once per checkout. `.envrc` places `target/release` and `target/debug` ahead of global installs on `PATH`, sets `DOCTRACK_ROOT="$PWD"`, and loads optional overrides from `.envrc.local`.

Before committing Rust changes, run the checks from `.github/workflows/ci.yml`:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release --bins
```

This repository tracks its own knowledge graph in `.doctrack/`, and CI runs `doctrack validate --all --strict`. After modifying code:

1. Run `doctrack impact <file>` to list affected notes. A new file prints none until a note covers it.
2. Add or update component notes under `.doctrack/components/<feature>/`, add new source files to the File Registry in `.doctrack/_project.md`, and set `last_updated` to today's UTC `YYYY-MM-DD` date.
3. Run `doctrack obsidian` whenever you add, move, or delete notes or change relationship or `summary` frontmatter.
4. Check the vault:
   ```bash
   doctrack validate --all --strict
   doctrack coverage
   doctrack-lsp --check .
   ```

To inspect indexing on another project, pass `--root <DIR>` with `RUST_LOG=dt_index=debug` to log skipped files and cache hits.

### Adding a language

1. Add the `tree-sitter-*` crate to `[workspace.dependencies]` in `Cargo.toml` and `crates/dt-index/Cargo.toml`.
2. Add a `*_queries()` function and a `language_for()` match arm in `crates/dt-index/src/symbols.rs`.
3. Add the file extension to `SUPPORTED_EXTENSIONS` in `crates/dt-index/src/symbols.rs`.
4. Add an `extracts_<language>_symbols` test next to `every_language_query_compiles`.

Step 4 is required. A malformed tree-sitter query fails to compile at runtime, so `extract_symbols` returns `Err` at `debug` level and skips every file of that language unless tests compile and run the query.

## Editor extensions

CI builds and tests both unpublished extensions in `.github/workflows/ci.yml`:

- **VS Code.** In the repository root, run `cargo build -p dt-lsp`. Then in `editors/vscode`, run `npm ci`, `npm test`, and `npm run package`. On Linux without a display, run `xvfb-run -a npm test`. See [editors/vscode/README.md](editors/vscode/README.md).
- **Zed.** Install the WebAssembly target once with `rustup target add wasm32-wasip1`. Then in `editors/zed`, run `cargo fmt --check`, `cargo clippy --target wasm32-wasip1 -- -D warnings`, `cargo test`, and `cargo build --release --target wasm32-wasip1`. See [editors/zed/README.md](editors/zed/README.md) for the manual release checklist.

## Working on the skill

Keep `skills/doctrack/SKILL.md` under 500 lines with `description` up to 1,024 characters, and place detailed workflows and templates under `skills/doctrack/references/`.

| File | Scope |
|------|-------|
| `skills/doctrack/SKILL.md` | Vault schema, tag taxonomy, session, edit, and refresh loops, and CLI summary. |
| `references/templates.md` | Note templates, link properties, callout layout, Mermaid rules, and path rules. |
| `references/writing.md` | Numbered prose rules loaded when writing or editing notes. |
| `references/init-workflow.md` | Resumable four-phase initialization and monorepo layout. |
| `references/reconcile.md` | Opt-in batched vault reconciliation loop and fact-preservation rules. |
| `references/resolve.md` | Autonomous and interactive `.doctrack/` merge-conflict resolution. |
| `references/migrations.md` | Version history and v1, v2, and v3 to v4 migration steps. |
| `references/harness-integration.md` | Skill installation, `AGENTS.md`, `setup-hooks`, and `doctrack-lsp`. |

`crates/dt-cli/src/install_skill.rs` embeds every file under `skills/doctrack/` into the `doctrack` binary through `EMBEDDED_SKILL_FILES`. When you add, remove, or rename a skill file, update `EMBEDDED_SKILL_FILES`, rebuild `doctrack`, and run `doctrack install-skill --force` to refresh `.agents/skills/doctrack/`.

## Evaluation and regression checks

Two Python tools score vault output:

- **Pinned regression suite in `eval/run.py`.** CI runs `doctrack` on a pinned `cue2code` commit, runs a `shared`, `local`, `personal`, and `shared` mode round-trip, checks mechanical reconciliation idempotence, and runs a scripted seeded-fault check. It fails when any metric regresses against `eval/baselines/cue2code.json`:
  ```bash
  python3 -m unittest discover -s eval/tests -v
  python3 eval/run.py run --doctrack target/release/doctrack --baseline eval/baselines/cue2code.json --mode-round-trip --reconcile-check
  python3 eval/run.py seeded selftest --doctrack target/release/doctrack
  ```
  When a change moves a score on purpose, regenerate `eval/baselines/cue2code.json` in the same pull request and explain which numbers changed. See [eval/README.md](eval/README.md) for check definitions and opt-in live-agent runs such as `agent-resolve`, `agent-interactive`, and `seeded run`.
- **Standalone scorer in `scripts/evaluate_vault.py`.** Measures any vault's coverage, graph density, tag validity, and diagram links, and compares snapshots stored in `benchmarks/`:
  ```bash
  uv run --with pyyaml python3 scripts/evaluate_vault.py . --print --source crates scripts
  uv run --with pyyaml python3 scripts/evaluate_vault.py /path/to/project --compare benchmarks/prev.json
  ```

## Roadmap and open work

- [docs/LOCAL_VIEWER_AND_NESTED_VAULTS.md](docs/LOCAL_VIEWER_AND_NESTED_VAULTS.md) specifies the local web viewer in `crates/dt-ui` for issue #30 and parent-to-child nested vaults for issue #31.
- [docs/ANALYSIS.md](docs/ANALYSIS.md) records an earlier architecture audit and open indexer and monorepo items, including nested `.gitignore` walking with the `ignore` crate, symbol overload disambiguation, and Maven and git-submodule monorepo detection.

## Submitting changes

1. Branch from `main` and add a test that fails without your change.
2. Run the Rust checks, `doctrack validate --all --strict`, and `eval/run.py`. Also run the extension checks if you changed `dt-lsp` or `editors/`.
3. Update affected `.doctrack/` notes when you change architecture, CLI flags, or crate modules.
4. Open a pull request stating what changed, why, and which checks you ran.

## Publishing a release

Pushing a `v*` tag triggers `.github/workflows/release.yml`. The workflow builds archives for `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, and `x86_64-pc-windows-msvc`, writes `checksums.txt`, attaches `install.sh` and `install.ps1`, and creates a GitHub Release:

1. Set the new `X.Y.Z` version in `Cargo.toml` under `[workspace.package].version`, `package.json`, and `skills/doctrack/SKILL.md` under `metadata.version`, and add release notes to `skills/doctrack/references/migrations.md`.
2. Run the CI and vault check commands and commit the version bump.
3. Create and push the annotated tag:
   ```bash
   git tag -a vX.Y.Z -m "Doctrack vX.Y.Z"
   git push origin vX.Y.Z
   ```
