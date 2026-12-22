# Doctrack

Doctrack stores a codebase knowledge graph in an Obsidian vault at `.doctrack/`, paired with a tree-sitter indexer in `doctrack` and `doctrack-lsp` and an [Agent Skills](https://agentskills.io) skill. Coding agents read and edit notes with file tools and call `doctrack` for symbol lookup, impact checks, link validation, and merge-conflict resolution across Claude Code, Codex, Cursor, Gemini CLI, Copilot, Antigravity, Windsurf, and OpenCode.

## Install

The one-line installers place prebuilt `doctrack` and `doctrack-lsp` binaries in `~/.local/bin`, write the skill to `.agents/skills/doctrack/`, and link `.claude/skills/doctrack` to it for Claude Code:

```bash
# Node.js / npx
npx github:Imminent-Latency/doctrack

# macOS and Linux
curl -fsSL https://raw.githubusercontent.com/Imminent-Latency/doctrack/main/install.sh | sh

# Windows PowerShell
irm https://raw.githubusercontent.com/Imminent-Latency/doctrack/main/install.ps1 | iex
```

| `npx` and `install.sh` | `install.ps1` | Effect |
| --- | --- | --- |
| `-g`, `--global` | `-Global` | Install the skill to `~/.agents/skills/doctrack/` and link `~/.claude/skills/doctrack`. |
| `--gitignore` | `-Gitignore` | Add a `# doctrack:start` block for the project skill and `.claude/settings.local.json` to `.gitignore`. |
| `--exclude` | `-Exclude` | Write the same block to `.git/info/exclude` so `git status` stays empty with zero repository diff. |
| `--no-lsp` | `-NoLsp` | Skip installing `doctrack-lsp`. |
| `--binaries-only` | `-BinariesOnly` | Install the binaries without writing skill files. |

Pass options to `npx`, or after `sh -s --` for `install.sh`:

```bash
npx github:Imminent-Latency/doctrack --exclude
curl -fsSL https://raw.githubusercontent.com/Imminent-Latency/doctrack/main/install.sh | sh -s -- --gitignore
curl -fsSL https://raw.githubusercontent.com/Imminent-Latency/doctrack/main/install.sh | sh -s -- -g --no-lsp
```

Other install paths:

- **Skill only.** Run `doctrack install-skill` offline from an existing binary, adding `--global`, `--gitignore`, or `--exclude` as needed. With `skills.sh`, run `npx skills add Imminent-Latency/doctrack` or add `-g`, then link `.claude/skills/doctrack` to `.agents/skills/doctrack` for Claude Code.
- **Cargo.** Run `cargo binstall doctrack dt-lsp` for prebuilt binaries, or `cargo install --git https://github.com/Imminent-Latency/doctrack doctrack dt-lsp` to compile from source.
- **Upgrades.** Run `doctrack update` to download newer binaries from GitHub Releases. If no prebuilt archive matches, `doctrack update` compiles from source with `cargo install`.

## Quick start

### Shared in Git

This is the default mode. Install doctrack above, then ask your coding agent to run `doctrack init`. The agent creates `.doctrack/`, maps the codebase into notes, writes `AGENTS.md` and an `@AGENTS.md` shim in `CLAUDE.md`, and installs Git hooks.

### Local without Git tracking

This mode keeps `.doctrack/` in the repository while leaving `AGENTS.md` and `CLAUDE.md` untouched, writing Claude hooks to `.claude/settings.local.json`, and excluding `.doctrack/`, project skills, and untracked agent hook files from Git:

```bash
# Zero repository diff using .git/info/exclude
npx github:Imminent-Latency/doctrack --exclude
doctrack init --exclude
doctrack setup-hooks auto

# Repo-wide optional using .gitignore (commit only .gitignore)
npx github:Imminent-Latency/doctrack --gitignore
doctrack init --gitignore
doctrack setup-hooks auto
```

After running those commands, ask your coding agent to run `doctrack init` to populate `.doctrack/`.

### Personal outside the repository

Run `doctrack init --mode personal`, then ask your coding agent to run `doctrack init`. Personal vaults live under `~/.local/share/doctrack/vaults/` on Linux, `~/Library/Application Support/doctrack/vaults/` on macOS, or `%APPDATA%\doctrack\vaults\` on Windows, and do not switch with git branches.

Switch storage modes later with `doctrack mode shared`, `doctrack mode local --gitignore`, `doctrack mode local --exclude`, or `doctrack mode personal`. Open `.doctrack/` or the directory printed by `doctrack vault path` in Obsidian to browse the graph, the Bases views in `_views.base`, and the architecture map in `_map.canvas`.

## Vault layout and linking

```text
project/
├── .doctrack/
│   ├── _project.md          # Project map and file registry
│   ├── _map.canvas          # Generated layered architecture map for Obsidian
│   ├── _views.base          # Obsidian Bases table views
│   ├── features/            # High-level functional units
│   ├── components/          # Implementation details, grouped by feature
│   ├── concepts/            # Patterns shared across features
│   ├── decisions/           # Architectural choices and rejected alternatives
│   ├── interfaces/          # Contracts between features or packages
│   ├── guides/              # Procedural steps for setup, build, test, and deploy
│   ├── specs/               # Machine-readable schemas and OpenAPI files
│   └── references/          # Links to existing repository documents
├── AGENTS.md                # Project instructions for coding agents
└── CLAUDE.md                # `@AGENTS.md` shim for Claude Code
```

In a monorepo, package notes live under `.doctrack/packages/<name>/`, while repository-wide concepts, decisions, and cross-package interfaces stay at the vault root.

Notes store structural relationships in quoted frontmatter link properties such as `feature`, `depends_on`, `used_by`, and `implements`, as well as `[[wikilinks]]` in prose. Each note also carries `aliases`, a one-line `summary`, and Mermaid diagrams. Agents follow the numbered writing rules in `skills/doctrack/references/writing.md` whenever they write or edit notes.

`doctrack` parses Rust, TypeScript, JavaScript, Python, Go, Java, C, and C++ with tree-sitter and caches extracted symbols in `.doctrack/.cache/`. It grades each note-to-code link as `Exact` for a resolved file path, `Strong` for a backtick identifier that matches a symbol, or `Fuzzy` for title similarity. Coverage and impact reports count only `Exact` and `Strong` links.

## CLI reference

Every query and mutation command accepts `--json` and `--root <DIR>`.

### Query and validate

| Command | Purpose |
|---------|---------|
| `doctrack coverage` | Report note counts, link tiers, stale file references, and undocumented files. |
| `doctrack validate [NOTE \| --all] [--strict]` | Check file paths, line bounds, wikilinks, tags, bullet and list limits, Mermaid blocks, and `` `name` in `path` `` pairs. |
| `doctrack docs <FILE>` | List the notes that document a source file. |
| `doctrack impact <FILE>` | List the notes affected by changes to a source file. |
| `doctrack nav [NOTE \| FILE]` | Show outgoing code targets for a note, incoming note references for a file, or vault totals. |
| `doctrack resolve <SYMBOL>` | Find where a symbol is defined and list the notes that document it. |
| `doctrack search <QUERY>` | Search note titles, summaries, tags, body lines, and symbols. |
| `doctrack backlinks <NOTE>` | List the notes whose wikilinks resolve to `<NOTE>`. |
| `doctrack stale` | List broken file references and broken or ambiguous wikilinks. |
| `doctrack refresh` | Print a prioritized plan of stale notes and undocumented files, and settle merge conflicts that the code decides. |

### Vault setup, Obsidian, and merges

| Command | Purpose |
|---------|---------|
| `doctrack init [--mode shared\|local\|personal] [--gitignore\|--exclude]` | Create an empty shared, local, or personal vault. |
| `doctrack mode [shared\|local\|personal] [--gitignore\|--exclude] [--keep-shared]` | Show or switch the vault mode, verify copied file hashes, update ignore blocks, and stage git changes without committing. |
| `doctrack vault path` | Print the active vault directory. |
| `doctrack mv <OLD> <NEW> [--dry-run]` | Move or rename a note and rewrite incoming `[[wikilinks]]`. |
| `doctrack obsidian [--check\|--dry-run]` | Write `_map.canvas`, per-feature `components/<feature>/_map.canvas` maps, folder `_overview.md` notes, colors, and bookmarks. |
| `doctrack merge-driver <BASE> <OURS> <THEIRS> [PATH]` | Merge YAML frontmatter and Markdown sections across three versions, or write typed conflict blocks instead of Git markers. |
| `doctrack resolve --list \| --apply <ID> \| --defer <ID> \| --flag <ID> \| --auto \| --check ...` | Inspect and settle open vault conflicts. Refuses any choice that drops a fact unless `--drop <FACT> --reason <WHY>` is given. |

### Hooks, upgrades, and reconciliation

| Command | Purpose |
|---------|---------|
| `doctrack setup-hooks [TARGET] [--install-script]` | Install hooks for `auto`, `claude`, `gemini`, `cursor`, `codex`, `copilot`, or `git`. |
| `doctrack migrate [--check\|--dry-run] [--harness-only\|--vault-only]` | Upgrade v2 and v3 repositories to `AGENTS.md`, `doctrack/audience/agent`, current hooks, and no `.mcp.json`. |
| `doctrack reconcile signal \| apply --mechanical \| plan \| next \| done \| score \| report \| facts` | Measure rule and code drift, apply deterministic fixes, and run opt-in batched agent passes with fact-loss checks. |
| `doctrack cache [status \| clear]` | Inspect or clear the `.doctrack/.cache/` symbol cache. |
| `doctrack install-skill [-g\|--global] [--force] [--no-claude-link] [--gitignore\|--exclude]` | Write the embedded Agent Skill, link `.claude/skills/doctrack`, and ignore the skill in Git when requested. |
| `doctrack update [--check] [--no-lsp] [--from-source]` | Check for or install `doctrack` and `doctrack-lsp` updates from GitHub Releases. |

Environment variables:

- `DOCTRACK_ROOT` overrides the project root directory.
- `DOCTRACK_VAULT` points `doctrack` at a specific vault directory.
- `DOCTRACK_DATA_DIR` changes where personal vaults are stored.
- `DOCTRACK_MAX_INDEXED_FILES` caps how many source files a build parses, defaulting to `20000`.
- `DOCTRACK_NO_UPDATE_CHECK=1` or `CI=1` disables release update notices during `doctrack coverage`.

## Hooks, merges, and maintenance

### Hooks

`doctrack setup-hooks auto` detects `.claude`, `.gemini`, `.cursor`, `.codex`, `.github/hooks`, or `.git`. `doctrack setup-hooks git` installs pre-commit and pre-merge validation checks and configures the `.doctrack/` merge driver. Every generated hook exits 0 with no output when `doctrack` is not on `PATH`, and the Git merge driver falls back to `git merge-file`.

Pass `--install-script` to write `.doctrack/hooks/session-start.sh` and wire session-start hooks to it. Fresh contributor or cloud sessions then download the pinned `doctrack` release on start. Set `DOCTRACK_SKIP_INSTALL=1` to skip the download, or set `DOCTRACK_INSTALL_DIR` and `DOCTRACK_VERSION` to override the target folder and release tag.

### Merge conflicts

With `doctrack setup-hooks git` enabled, concurrent edits to `.doctrack/*.md` merge by YAML key and Markdown section or write structured conflict blocks. `doctrack refresh` calls `doctrack resolve --auto` to settle conflicts where the merged code gives a clear answer. List remaining conflicts with `doctrack resolve --list` and settle them with `--apply`, `--defer`, or `--flag`.

### Migrations and reconcile passes

Run `doctrack migrate --dry-run` and `doctrack migrate` to upgrade v2 or v3 setups. When an older vault falls behind current note rules or source changes, `doctrack refresh` and `doctrack reconcile signal` report that a pass is worth running. `doctrack reconcile apply --mechanical` fixes table link pipes, retired tags, and broken links with a single target without calling an agent. If you ask an agent for a full pass, `doctrack reconcile plan`, `next --yes`, `done <BATCH>`, and `report` process one batch per commit and block lost facts.

## Editor integration

In source files, `doctrack-lsp` puts a CodeLens note count at the top of documented files and above documented symbols, scopes hover, go-to-definition, and find-references to symbol declaration names, and provides the `doctrack.openInObsidian` command. In vault notes, code references work as clickable links with resolution hovers and `doctrack validate` diagnostics, and workspace symbol search finds notes by title, alias, or file name.

Unpublished extensions in [`editors/vscode`](editors/vscode), for VS Code, Cursor, Antigravity, and Windsurf, and [`editors/zed`](editors/zed) start `doctrack-lsp` when a workspace contains `.doctrack/`. Other editors can point their Language Server Protocol client at `doctrack-lsp`. Run `doctrack-lsp --check .` to print the resolved index for debugging.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for the crate layout, test suites, skill embedding, and vault regression checks.

## License

MIT
