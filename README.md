# spool

Single-lane serial agent harness. Built around one API provider (freeinference, strict 1-concurrency), so agents never run in parallel — they run as serialized pipeline stages with disposable contexts, keeping the orchestrator's context clean.

First job: kernel build pipeline (spec → implement → build → verify).

## Dev loop (no local Rust toolchain)

This repo builds on GitHub Actions; the local machine never installs Rust or Node.

1. Edit source, commit, push to `main`.
2. Actions builds the Windows exe and uploads it as artifact `spool-windows-exe`.
3. Download the artifact from the run page and run it locally.

UI iteration needs no build at all: `ui/` is plain HTML/CSS/JS (no bundler, no node_modules) — open `ui/index.html` in a browser to see the shell with mock data.

## Running

Config lives in `~/.spool/config.json` (`base_url`, `api_key`, `model` — never committed). Pipelines in `~/.spool/pipelines/<name>.json`. Type `/run toy` in the app's input box, or run headless: `spool.exe --run toy`. Events land in `~/.spool/runs/<run-id>/events.jsonl`, per-stage reports in `<run-id>/<stage>/report.md`. `/stop` aborts between turns and kills the running child process.

## Layout

- `ui/` — frontend, no build step, plain files
- `src-tauri/` — Rust backend (Tauri 2)
- `.github/workflows/build.yml` — Windows build, uploads exe artifact

See `AGENTS.md` for the architecture decisions and contracts.
