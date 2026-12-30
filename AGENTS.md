# spool

Single-user coding harness. One user, one provider (freeinference, strictly 1 concurrent request). One chat.

## Core decisions (do not relitigate without the user)

- One chat is the whole interface. The main agent codes with the user: file tools, run_cmd, and the task tool.
- Serialization is a call stack, not a pipeline. task spawns a fresh-context subagent; the main conversation pauses, the subagent runs to completion below it, its final message returns as the tool result. Nothing ever branches, so the 1-concurrency lane is never contended by design.
- Disposable contexts: subagent contexts die when the task returns; only the report grafts back onto the main conversation. The main thread stays linear and clean.
- The harness owns everything mechanical below the model: the API lane (retry with backoff inside the client - transport errors never reach an agent), process-tree kill, output caps (~8KB) so no agent floods another.
- Handoff = the subagent's final message. No context ever carries file content that a path could carry instead.
- Agents exist for context sanitation, not parallelism.

## Stack constraints

- Tauri 2 desktop app. Frontend `ui/` is plain HTML/CSS/JS, no bundler, no node_modules.
- The user's PC is low on storage: never install Rust or Node locally. All compilation happens on GitHub Actions (windows-latest, public repo = free minutes), artifact is the raw exe. UI changes are verified by screenshotting `ui/index.html` in a local browser.
- UI look: stacked panels, no drawn borders (elevation by background tone), rounded corners (12px panels, 9px inner rows), Segoe UI, Lucide icons from the local library (ui/lucide.min.js, never CDN), accent #3ecf9a only on small elements. Taste reference: Desktop\UI\taste-test\r2\01-agent-stacked.html. NO pipeline rails, stage lists, or kanban-ish structures - the user rejected that direction explicitly.

## State (v0.3, verified working end-to-end)

- Chat flow: user message -> main agent loop (max 80 turns) -> tool calls or task -> assistant reply. Session persists in `~/.spool/session.json`; events in `~/.spool/events.jsonl`.
- Config: `~/.spool/config.json` - base_url, api_key, model, workspace. Key never enters the repo. Workspace is the folder agents work in (set it to the user's project).
- Prompt overrides: `~/.spool/agents/main.md` and `subagent.md`; embedded defaults in `src-tauri/prompts/`.
- Headless test: `spool.exe --ask "..."` -> answer at `~/.spool/last-ask.md`, events at `~/.spool/events.jsonl`. Note: PowerShell `&` does not wait on the GUI-subsystem exe - poll the files instead.
- Not built yet: streaming, diff-approval on edits, subagent report viewer in UI (currently one summary line), nested tasks (subagents cannot spawn subagents).
