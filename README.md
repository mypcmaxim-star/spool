# spool

Single-user coding harness. One chat, one serial API lane (freeinference, strictly 1 concurrent request). The main agent codes with you and delegates self-contained chunks of work to fresh-context subagents via the task tool; only the subagent's report comes back, so the main conversation stays clean no matter how dirty the work was.

Serialization here is a call stack, not a pipeline: the main conversation pauses at a task call while the subagent runs below it, one thing flows back up, the spine continues. Nothing ever branches, which is why the 1-concurrency lane costs nothing.

## Using it

1. Config: `~/.spool/config.json` - `base_url`, `api_key`, `model`, and `workspace` (the project folder the agent works in; never committed).
2. Run `spool.exe`, type in the chat. The agent reads/writes files, runs commands (output tail-capped), and delegates via task when work would flood its context.
3. Stop button or closing intent: the stop button aborts between turns and kills any running child process.
4. New chat clears the session. The conversation persists in `~/.spool/session.json` across restarts.

Prompt overrides live in `~/.spool/agents/main.md` and `subagent.md` (edit without rebuilding; embedded defaults in `src-tauri/prompts/`). Headless test: `spool.exe --ask "..."` writes events to `~/.spool/events.jsonl` and the answer to `~/.spool/last-ask.md`.

## Dev loop (no local Rust toolchain)

This repo builds on GitHub Actions; the local machine never installs Rust or Node.

1. Edit source, commit, push to `main`.
2. Actions builds the Windows exe and uploads artifact `spool-windows-exe`.
3. Download from the run page and run locally.

`ui/` is plain HTML/CSS/JS, no bundler - open `ui/index.html` in a browser for UI iteration with a mocked backend.
