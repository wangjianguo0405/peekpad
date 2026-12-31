# peekpad-local MCP server

A tiny zero-dependency Node.js MCP server (stdio) that lets an MCP client build,
test, start and stop Peekpad on the Windows machine it runs on. It is meant for
local development only; it is not part of the app.

## Requirements

- Node.js 18+ on `PATH` (or point `command` at an absolute `node.exe`).
- Run it on the Windows machine where the repo lives; the project root is
  resolved from this file's location (`tools/mcp-peekpad/server.cjs` → two
  levels up).

## Register it with your MCP client

### One step on Windows

Double-click `install.cmd`, or run `node tools\mcp-peekpad\install.cjs`.
It writes the `peekpad-local` entry into
`%LOCALAPPDATA%\Claude-3p\claude_desktop_config.json` (an existing file is
backed up to `.bak` first; other keys are kept), using the `node.exe` that ran
the script and this folder's `server.cjs`. Fully quit and restart Claude
Desktop afterwards. Pass `--config <path>` to target a different file.

### Manually

Add an entry to the client's `mcpServers` config (for Claude Desktop on 3P:
that same `%LOCALAPPDATA%\Claude-3p\claude_desktop_config.json`, opened by
Settings → Developer → Edit Config; then fully quit and restart the app):

```json
{
  "mcpServers": {
    "peekpad-local": {
      "command": "node",
      "args": ["<repo>\\tools\\mcp-peekpad\\server.cjs"]
    }
  }
}
```

Use an absolute path for `server.cjs` (and for `node` if it is not on the
client's `PATH`). Keep the JSON backslashes escaped.

## Tools

| Tool | Purpose |
| --- | --- |
| `peekpad_status` | Running `peekpad.exe` processes and debug/release exe build times. |
| `peekpad_stop` | `taskkill /IM peekpad.exe /F` (no-op when not running). |
| `peekpad_build` | `cargo build -p peekpad` (`profile`: `debug` default, `release`). |
| `peekpad_start` | Launch `target/<profile>/peekpad.exe` detached if not running. |
| `peekpad_restart` | Stop, then start `target/<profile>/peekpad.exe`. |
| `peekpad_test` | `cargo test --workspace` (or with custom `args`). |
| `run_command` | Run any shell command in the repo root (or a given `cwd`) with a timeout. |

Commands run one at a time. Output is captured (stdout and stderr, each capped
at roughly 30k characters) and the process tree is killed on timeout.

## Local test

```bash
node tools/mcp-peekpad/server.cjs
```

Then paste one JSON-RPC line per request, e.g.:

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"manual","version":"0"}}}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"peekpad_status","arguments":{}}}
```

Protocol messages are written as newline-delimited JSON on stdout; logs go to
stderr.
