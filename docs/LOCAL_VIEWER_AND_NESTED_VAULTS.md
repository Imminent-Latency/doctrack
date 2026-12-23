# Doctrack Local Web Viewer (`dt-ui`) & Nested Vaults

*Design spec agreed 2026-12-16 for [#30](https://github.com/Imminent-Latency/doctrack/issues/30) and [#31](https://github.com/Imminent-Latency/doctrack/issues/31). Revised 2026-12-23 after checking it against the v4.4.0 code.*

## Sequencing

- **Phase 1 (#30 — Local Web Viewer):** Ship `crates/dt-ui` for single-vault projects with clean multi-vault URL and state extension points, embedded in both `doctrack ui` and `doctrack-lsp`, plus a native VS Code Webview side panel.
- **Phase 2 (#31 — Nested Vaults):** Add one-way parent→child nested `.doctrack/` vaults, nearest-vault CLI/LSP routing, lazy child code indexing, and the `dt-ui` vault switcher and projected parent back-context.

### Delivery order

Each row is one pull request that ships on its own. Row 1 moves ahead of the viewer because it fixes wrong coverage numbers today.

| # | Issue | Pull request | Needs |
|---|-------|--------------|-------|
| 1 | #31 | One path filter for the index walk, the watcher and the LSP. It prunes nested vaults and never prunes the project root. | none |
| 2 | #30 | Move search and the map graph from `dt-cli` to `dt-index`, and the watch loop from `dt-lsp` to `dt-watch`. No behavior change. | none |
| 3 | #30 | `crates/dt-ui` with rendered notes, wikilinks, code-ref badges and backlinks, plus `doctrack ui`. | 2 |
| 4 | #30 | Sidebar, `Cmd+K` search and live reload. | 3 |
| 5 | #30 | SVG architecture map. | 2, 3 |
| 6 | #30 | Viewer inside `doctrack-lsp`, hover links and `doctrack.openViewer`. | 3 |
| 7 | #30 | VS Code side panel. | 6 |
| 8 | #30 | Obsidian transition: remove the `obsidian://` links and the automatic `doctrack obsidian` runs. | 4, 5, 6, 7 |
| 9 | #31 | `[children]`, `[[@child]]` links and validation. | 1 |
| 10 | #31 | Nearest-vault CLI routing, `--all-vaults` and hooks. | 9 |
| 11 | #31 | Child vaults in the LSP and `dt-ui`. | 6, 9 |

Row 8 comes last so that no release leaves users without a working viewer.

---

## Phase 1: Built-In Local Web Viewer (`dt-ui`, #30)

### 1. Crate & Server Lifecycle
- New workspace crate: `crates/dt-ui` (`dt-index ← dt-watch ← dt-ui`), consumed by both `dt-cli` (`doctrack ui`) and `dt-lsp` (`doctrack-lsp`).
- **`doctrack-lsp` runtime:** Binds an HTTP listener on `127.0.0.1` during `initialize`, only when a vault exists. Hover links need the port, so the listener must be bound before the first hover. It lives as long as the `doctrack-lsp` process. Workspaces without a vault open no port.
- **`doctrack ui` runtime:** Standalone CLI subcommand (`doctrack ui [--port <N>] [--no-open]`) hosting the same `dt-ui` router backed by `Arc<ArcSwap<Index>>` and `dt-watch` live reload.
- **Port:** Derive a port in 20000 to 29999 from the SHA-256 of the vault path. Fall back to an ephemeral port when it is taken, for example by a second editor window. A fully ephemeral port would break open browser tabs on every editor restart. It would also reset the editor toggle, because browsers key `localStorage` by origin, and the port is part of the origin.
- **Shared code moves first.** `dt-cli` will depend on `dt-ui`, so `dt-ui` cannot call code in `dt-cli`.
  - `search` in `crates/dt-cli/src/commands.rs` and the graph code in `crates/dt-cli/src/obsidian.rs` move to `dt-index`.
  - `run_watcher` in `crates/dt-lsp/src/server.rs` moves to `dt-watch`. It owns the symbol cache and nav cache writes, which `doctrack ui` needs too.
  - `FileWatcher::start` returns a channel with one receiver. It becomes a `tokio::sync::broadcast` channel, so LSP diagnostics and viewer reloads can both listen.
- **Watcher shutdown:** The watcher thread never ends, and `doctrack-lsp` calls `process::exit(0)` to get past it. The thread gets a stop signal, so `doctrack ui` ends on Ctrl-C and Phase 2 can drop idle child watchers.

#### Request safety

Any web page can send requests to a localhost port, and notes in a cloned repository are untrusted input.

- Accept `GET` only. Send no CORS headers.
- Reject a request whose `Host` name is not `127.0.0.1` or `localhost`. This blocks DNS rebinding.
- Resolve `/note/<path>` through `Index::vault_notes`, never by joining the path onto the vault folder.
- Escape raw HTML in notes, drop `javascript:` links, and run Mermaid with `securityLevel: "strict"`.
- Send a Content Security Policy that allows only the viewer's own scripts, and `frame-ancestors 'self' vscode-webview:`.
- Known limit: other users logged in to the same machine can read the viewer. `doctrack ui` prints the address it listens on.

### 2. Editor Integration & Round-Trip Links
- **LSP hover format (`crates/dt-lsp/src/hover.rs`):**
  - Primary clickable note title opens the rendered local viewer (`http://127.0.0.1:<port>/note/<vault-rel-path>#L<1-based-line>`).
  - Secondary `[Source]` link opens the raw file directly (`file:///...#L<n>`).
  - `dt-ui` and `doctrack.openViewer` replace the `obsidian://` hover links and `doctrack.openInObsidian` in delivery row 8. Until then both links show.
- **VS Code / Cursor / Antigravity / Windsurf (`editors/vscode`):**
  - Opens CodeLens notes, status bar clicks and hover titles in a **VS Code Webview side panel** beside the code.
  - VS Code opens an `http://` link in a hover in the browser, and an extension cannot intercept the click. The extension's `provideHover` middleware rewrites viewer links to trusted `command:doctrack.openViewer` links instead. The existing `showDocument` middleware catches the server's own open requests.
  - The panel is an iframe on the viewer URL. The extension passes the URL through `vscode.env.asExternalUri`, so Remote SSH and WSL work, where `doctrack-lsp` runs on another machine.
  - Inside the panel, code links post a message to the extension, which calls `showTextDocument`. A `vscode://` link from an iframe is not reliable.
- **Zed / Neovim / Helix:**
  - Clicking the hover note title opens the localhost URL in the browser with rendered Markdown, Mermaid, callouts, and `#L` scroll/highlight.
- **Return links back to editor:**
  - Every resolved code ref and the "Edit in editor" button emit editor deep links (`zed://file/<abs>:<line>`, `vscode://file/<abs>:<line>`, `cursor://file/<abs>:<line>`).
  - Auto-detected from LSP `initialize.clientInfo.name` (defaulting sensibly in standalone `doctrack ui`) with a persistent UI toggle to override.

### 3. Phase 1 (v1) Feature Surface
Full browsing parity with Obsidian, powered live by `dt-index` and `dt-watch`:
- **Rendered Note View:**
  - Markdown rendering, Obsidian-style callouts (`> [!abstract]`, `> [!info]-`, `> [!warning]`, etc.), and offline Mermaid diagram rendering.
  - Syntax highlighting for the languages doctrack already parses, using the highlight queries that ship with the tree-sitter grammars. Other fenced blocks render as plain text.
  - A `![[_views.base#<view>]]` embed renders as a built-in table for the views `VIEWS_BASE` ships, and as a one-line note for any other view. Every `_project.md` from the template holds one of these embeds, and only Obsidian can evaluate Bases.
  - Clickable `[[wikilinks]]` resolved through `dt-index`.
  - Live inline code-ref badges (`` `symbol` in `path` ``) showing `dt-index` resolution status (`Resolved`, `Moved`, `Stale`, `Ambiguous`) and jumping directly to the code location in the editor.
  - Compact frontmatter property bar (`type`, `status`, `tags`, `feature`, `depends_on`, `used_by`, `implements`, `files`).
  - Backlinks list, `#L<n>` target line highlighting/scrolling, "Edit in editor" button, and live reload over SSE/WebSocket when `dt-watch` reindexes.
- **Navigation & Search:**
  - Collapsible sidebar grouped by note type/folder with type color indicators.
  - Instant `Cmd+K` fuzzy search across note titles, aliases, summaries, body lines, and code symbols (`nucleo-matcher` via `dt-index`).
- **Interactive Architecture Map:**
  - Extract shared dependency-layering and edge-selection logic (`layout_layered_rows`, `pair_dependencies`, `strongest_edges`, `TYPE_COLORS`) out of `crates/dt-cli/src/obsidian.rs` into a shared layout module.
  - Render an interactive SVG map (feature dependency layers + drill-down per-feature component maps + cross-cutting directory) with pan/zoom and click-to-open.
- **Deferred to v1.1:**
  - Health / Coverage / Staleness dashboard view.
  - `doctrack export` static HTML site generator for PR previews / GitHub Pages.

### 4. Frontend Stack & Packaging (Pure-Rust Build)
- `cargo install --git` and release CI workflows must remain **pure Rust** with zero Node.js build step.
- **Rust-side rendering:** `dt-ui` parses and renders Markdown + `[[wikilinks]]` + callouts + live code-ref spans + Architecture Map SVG directly in Rust using `dt-index` (no duplicated ref/wikilink parsers in JS).
  - `pulldown-cmark` reports the byte offset of every element. The renderer uses the offsets for `#L<n>` anchors and to place the badges that `dt_index::refs::scan` finds.
  - `axum` serves the routes on the `tokio` runtime `doctrack-lsp` already uses.
- **Embedded assets:** Thin vanilla JS/CSS (navigation, `Cmd+K` modal, SVG pan/zoom, SSE live reload, editor scheme picker) plus a vendored minified Mermaid bundle committed under `crates/dt-ui/assets/` and embedded via `include_bytes!`.
- Works 100% offline and complies cleanly with VS Code Webview CSP (no external CDN dependencies).

### 5. URL & API Seams for Phase 2
- Single-vault Phase 1 routes: `/note/<path>`, `/map`, `/api/search`, `/api/events`.
- Reserve `/v/<child-id>/...` prefix so Phase 2 nested vaults layer on cleanly without breaking Phase 1 routes.

### 6. Obsidian Transition
- Keep `.doctrack/`'s plain-Markdown + YAML frontmatter + `[[wikilinks]]` + Mermaid vault format intact (Obsidian users can still open `.doctrack/` if they choose).
- Keep `doctrack obsidian` as an opt-in legacy command (reusing the extracted graph layout module).
- Stop writing `_map.canvas`, `_overview.md` and `.obsidian/` files by default. Three places run `doctrack obsidian` today: the browsing step in `crates/dt-cli/src/migrate.rs`, and the agent instructions in `skills/doctrack/SKILL.md` and `skills/doctrack/references/init-workflow.md`. The `doctrack init` command itself does not.
- Vaults that already have a `_map.canvas` keep it current. `doctrack migrate` and the skill instructions run `doctrack obsidian` only when that file exists.
- Replace `obsidian://` hover links and `doctrack.openInObsidian` with `dt-ui` (`doctrack.openViewer`).

---

## Phase 2: Nested `.doctrack` Vaults (`#31`)

### 1. Core Architectural Rule: Parent as Composition Root
- **No sibling-to-sibling vault crosstalk on disk.** Each child vault (`services/billing/.doctrack/`, `apps/web/.doctrack/`) stays 100% self-contained: it documents its internals and its own `interfaces/` boundaries without referencing parent or sibling vaults. Moving a child folder or extracting it into a standalone repo breaks zero links.
- **Parent owns all cross-project bridges:** System-wide `interfaces/`, `concepts/`, `decisions/`, and the top-level architecture map live in the parent vault and link *down* into child vaults.
- **Layout guideline:** Tightly coupled packages sharing code/types stay in a single root vault (`.doctrack/packages/{name}/`); loosely coupled or independently owned sub-projects use nested vaults bridged by the parent.

### 2. Child Discovery & Automatic Subtree Pruning (Hybrid)
- **Explicit child declaration:** Parent's `.doctrack/doctrack.toml` declares real child vaults under `[children]`, mapping a stable short ID to a repo-relative path:
  ```toml
  [children]
  billing = "services/billing"
  auth = "services/auth"
  ```
  `vault_location::locate(&parent_root.join(child_rel))` finds each child vault, with three changes:
  - `DOCTRACK_VAULT` applies only to the root project. Today `locate` returns that one vault for every root, so every child would resolve to the parent vault.
  - Mode detection reads the `.gitignore` files between the child and the Git root. Today a child under a root `.gitignore` that lists `.doctrack/` reports `shared` although Git ignores it.
  - A declared personal child has no `.doctrack/` folder in the repository, so the walk prunes it by its declared path.
- **Config writes keep other tables:** `VaultConfig` in `crates/dt-cli/src/reconcile.rs` reads only `[reconcile]` and rewrites the whole file, so finishing a reconcile pass would delete `[children]`. The type moves to `dt-index`, uses the `toml_edit` crate, and keeps tables and comments it does not own.
- **Automatic code-walk pruning:** The code scan prunes *any* nested directory containing a `.doctrack/` folder (whether declared in `[children]` or not). This ensures both declared sub-projects and nested test fixtures (such as `eval/tests/fixture/.doctrack` in this repository) never double-index or pollute the parent's coverage report.
  - One filter in `dt-index` decides what is indexed. `build_file_lookup`, the un-imported docs scan, the watcher, `did_open` and `did_save` all call it. Today only the first two skip folders such as `target/`, so an edit there or in a pruned child would add it back to the index.
  - The filter never prunes the project root. Today `--root .` and a project folder whose name starts with a dot skip the whole walk, because the root's own name matches the hidden-folder rule.
  - A parent note may still name a child file by its full path. That one file is indexed in the parent. A bare file name never matches inside a child.
  - `doctrack coverage` prints one line that lists pruned folders not declared in `[children]`, so a forgotten child is visible.

### 3. Parent→Child Link Syntax & Validation
- Syntax: `[[@<child-id>]]` targets the child vault's `_project.md`; `[[@<child-id>/<note-path>]]` (with optional `#heading` / `|alias` / `\|alias` in tables) targets a specific note inside that child.
- Allowed in note prose, Markdown tables, and frontmatter link properties (`depends_on`, `related`, `implements`, etc.).
- Moving a child directory only requires updating its path in parent `doctrack.toml`; parent links using `@<child-id>` remain intact.
- **`doctrack validate` rules:**
  - Verifies `<child-id>` is declared in the current vault's `[children]`, the child folder exists, and the target note resolves unambiguously inside the child. Each failure is an error.
  - When the child folder exists but its vault does not, `validate` prints an info line and leaves the link unchecked, also under `--strict`. A `local` or `personal` child vault exists on one person's machine, so CI and teammates never have it.
  - Any `@<id>` link inside a child vault (which does not declare siblings) fails validation automatically, enforcing the no-sibling-crosstalk rule.
- **`doctrack mv` in a child** looks for an enclosing vault that declares the child and rewrites the `[[@<child-id>/...]]` links in it. With no enclosing vault, as in a standalone checkout, it changes only the child.
- `scripts/evaluate_vault.py` and `eval/checks/structure.py` parse wikilinks themselves. Both learn the `@` form, or every bridge link counts as broken.
- Known limit: Obsidian shows `[[@billing/...]]` as an unresolved link, and clicking it creates a stray note. Links between vaults work only in `dt-ui` and the LSP.

### 4. CLI Routing & Rollup
- **Nearest-vault discovery:** Running `doctrack` inside any subdirectory walks up to the nearest enclosing `.doctrack/` (or personal-mode mapped root in `vaults.json`).
  - The walk stops at the Git root, so a stray `.doctrack/` in a home folder is never picked up.
  - `--root` and `DOCTRACK_ROOT` turn the walk off. `doctrack init` never walks up, because it creates a vault where it runs.
- **File-targeted commands (`impact`, `docs`, `nav`):** Automatically route `<file>` to its nearest owning vault (so `doctrack impact services/billing/src/pay.rs` run from the monorepo root targets `services/billing/.doctrack/`).
- **Vault-wide commands (`coverage`, `validate --all`, `refresh`):**
  - Scope to the current (parent) vault by default so large monorepos stay fast.
  - Print a brief summary note when `[children]` are declared.
  - Support `--all-vaults` to run across the parent plus every declared child vault (e.g. for monorepo CI: `doctrack validate --all --all-vaults --strict`).
- **Hooks cover child vaults:** The Git hooks and the Claude edit hook handle only the root vault today.
  - A commit that changes only `services/billing/.doctrack/` skips both `doctrack validate` and the conflict-marker check. The hooks match `.doctrack/` anywhere in the staged paths and validate each changed vault.
  - The Claude edit hook strips the path up to `.doctrack/` and validates the rest against the root vault. A child note then reports "Note not found in vault", or checks a root note with the same path. The hook passes the full path, and the CLI routes it to the owning vault.

### 5. LSP & `dt-ui` Multi-Vault Loading
- **Nearest-vault workspace fallback:** If an editor opens a subfolder or single file instead of the repo root, `doctrack-lsp` walks up to the nearest enclosing vault.
- **Eager note headers, lazy code indexes:**
  - On LSP startup at a parent root, eagerly parse note metadata/headers for declared `[children]` (fast Markdown-only pass, no tree-sitter). This makes workspace symbol search (`Cmd+T`), parent `@child` link validation, and `dt-ui`'s vault switcher work immediately.
  - Build a child's tree-sitter code index and start its file watcher lazily on first opened file inside that child subtree or first navigation into that child in `dt-ui`.
- **`dt-ui` parent→child browsing:**
  - Mounts child vaults at `/v/<child-id>/note/...` and `/v/<child-id>/map` with a top-bar vault switcher and breadcrumb back to the parent.
  - Projects parent-owned cross-links as a read-only "Referenced by parent" section when viewing a child note from the parent viewer, without writing upward links into child files.
