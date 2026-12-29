# spool

Serial single-lane agent harness. Personal tool: one user, one provider (freeinference, strictly 1 concurrent request).

## Core decisions (do not relitigate without the user)

- Agents exist for context sanitation, not parallelism. The lane is strictly 1; pipeline stages run one at a time.
- Disposable contexts: retry-heavy / die-fast tasks (kernel builds) run in subagents whose context dies at stage end. The orchestrator receives only a written report. The orchestrator's context accumulates decisions and results, never process noise.
- Handoffs are two things: (1) a written report returned to the orchestrator, and (2) artifacts written to disk that downstream agents read by path. No context ever carries file content that a path could carry instead.
- The harness owns everything mechanical below the model: the API lane (retry with backoff inside the client — transport errors must never reach an agent), process timeouts and process-tree kill. Models own only decisions.
- Fixed pipeline first: spec → implement → build → verify. Failure reports feed back into implement.

## Stack constraints

- Tauri 2 desktop app. Frontend `ui/` is plain HTML/CSS/JS, no bundler, no node_modules.
- The user's PC is low on storage: never install Rust or Node locally. All compilation happens on GitHub Actions (windows-laster, public repo = free minutes), artifact is the raw exe. UI changes are verified by screenshotting `ui/index.html` in a local browser.
- UI look: stacked panels, no drawn borders (elevation by background tone), rounded corners (12px panels, 9px inner rows), Segoe UI, Lucide icons from the local library (ui/lucide.min.js, never CDN), accent #3ecf9a only on small elements (dots, spinner, token counts). Taste reference: Desktop\UI\taste-test\r2\01-agent-stacked.html.

## State

- v0.2 runtime exists: fixed pipeline from `~/.spool/pipelines/<name>.json`, serial agent loop with tools (run_cmd / read_file / write_file / list_dir, output tail-capped), one-lane client with backoff retry below the model, per-stage `report.md` + run `events.jsonl` under `~/.spool/runs/`, live UI via Tauri events.
- Conventions below are PROVISIONAL and exist to be broken against the running app:
  - Agent prompt overrides live in `~/.spool/agents/<type>.md`; embedded defaults in `src-tauri/prompts/`.
  - A stage's final message IS its report; nothing else survives into the orchestrator.
  - Tool results are capped (~8KB) so no stage can flood another.
- Not built yet: feedback loop (failed stage report feeding back into implement), orchestrator-as-LLM, token metrics from real usage, resume of interrupted runs.
- Config: `~/.spool/config.json` (base_url, api_key, model) - key never enters the repo.
- CLI mode: `spool.exe --run <name>` runs a pipeline headless, log at `~/.spool/last-cli-run.log`.
