#!/usr/bin/env node
// Peekpad local MCP server — stdio, JSON-RPC 2.0, zero dependencies.
//
// Lets an MCP client (Claude desktop) build, test, start and stop Peekpad on
// the machine where this process runs. Everything is executed in the repo
// root (two levels above this file); stdout is reserved for the MCP protocol
// and all logging goes to stderr.

'use strict';

const { spawn } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const readline = require('node:readline');

const ROOT = path.resolve(__dirname, '..', '..');
const IS_WIN = process.platform === 'win32';
const SERVER_NAME = 'peekpad-local';
const SERVER_VERSION = '1.0.0';
const DEFAULT_PROTOCOL = '2025-06-18';
const MAX_OUTPUT = 30000; // characters kept per stream
const MAX_CAPTURE = 2 * 1024 * 1024; // bytes buffered per stream while running

const EXES = {
  debug: path.join(ROOT, 'target', 'debug', 'peekpad.exe'),
  release: path.join(ROOT, 'target', 'release', 'peekpad.exe'),
};

function log(...args) {
  process.stderr.write(`[${SERVER_NAME}] ${args.join(' ')}\n`);
}

// Run at most one command at a time so two builds never fight over target/.
let chain = Promise.resolve();
function enqueue(task) {
  const run = chain.then(task, task);
  chain = run.catch(() => {});
  return run;
}

function killTree(child) {
  if (!child || !child.pid) return;
  if (IS_WIN) {
    try {
      spawn('taskkill', ['/PID', String(child.pid), '/T', '/F'], {
        windowsHide: true,
        stdio: 'ignore',
      });
    } catch {}
  } else {
    try {
      child.kill('SIGKILL');
    } catch {}
  }
}

function truncate(text) {
  if (text.length <= MAX_OUTPUT) return text;
  const half = Math.floor(MAX_OUTPUT / 2);
  const omitted = text.length - half * 2;
  return `${text.slice(0, half)}\n... [${omitted} characters omitted] ...\n${text.slice(-half)}`;
}

// MCP hosts often launch servers with a trimmed environment; make sure cargo
// (installed under %USERPROFILE%\.cargo\bin) is still reachable.
function baseEnv() {
  const env = { ...process.env };
  if (IS_WIN) {
    const home = env.USERPROFILE || os.homedir();
    const cargoBin = path.join(home, '.cargo', 'bin');
    const cur = env.PATH || env.Path || '';
    if (fs.existsSync(cargoBin) && !cur.toLowerCase().includes(cargoBin.toLowerCase())) {
      env.PATH = cur ? `${cargoBin};${cur}` : cargoBin;
      if (env.Path && env.Path !== env.PATH) delete env.Path;
    }
  }
  return env;
}

// Spawn a command line through the platform shell, capture output, enforce a
// timeout and return { code, stdout, stderr, timedOut, ms }.
function runProcess(command, { cwd = ROOT, timeoutMs = 120000, env = {} } = {}) {
  return new Promise((resolve) => {
    const started = Date.now();
    let child;
    let stdout = '';
    let stderr = '';
    let outBytes = 0;
    let errBytes = 0;
    let timedOut = false;
    let settled = false;

    const finish = (code, signal, extraError) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      if (extraError) stderr += `${stderr ? '\n' : ''}${extraError}`;
      resolve({
        code: typeof code === 'number' ? code : null,
        signal: signal || null,
        stdout,
        stderr,
        timedOut,
        ms: Date.now() - started,
      });
    };

    try {
      child = spawn(command, {
        cwd,
        shell: true,
        windowsHide: true,
        env: { ...baseEnv(), ...env },
        stdio: ['ignore', 'pipe', 'pipe'],
      });
    } catch (err) {
      resolve({
        code: null,
        signal: null,
        stdout: '',
        stderr: `Failed to start: ${err.message}`,
        timedOut: false,
        ms: Date.now() - started,
      });
      return;
    }

    const timer = setTimeout(() => {
      timedOut = true;
      killTree(child);
      // Give taskkill a moment, then settle even if no close event arrives.
      setTimeout(() => finish(null, null, `Timed out after ${timeoutMs} ms; process tree killed.`), 2000);
    }, timeoutMs);

    child.stdout.on('data', (chunk) => {
      if (outBytes >= MAX_CAPTURE) return;
      outBytes += chunk.length;
      stdout += chunk.toString('utf8');
    });
    child.stderr.on('data', (chunk) => {
      if (errBytes >= MAX_CAPTURE) return;
      errBytes += chunk.length;
      stderr += chunk.toString('utf8');
    });
    child.on('error', (err) => finish(null, null, `Process error: ${err.message}`));
    child.on('close', (code, signal) => finish(code, signal, null));
  });
}

function formatRun(result) {
  const lines = [];
  if (result.timedOut) lines.push('status: TIMED OUT');
  else lines.push(`exit code: ${result.code === null ? '(none)' : result.code}`);
  lines.push(`duration: ${(result.ms / 1000).toFixed(1)}s`);
  const out = result.stdout.trimEnd();
  const err = result.stderr.trimEnd();
  if (out) lines.push('--- stdout ---', truncate(out));
  if (err) lines.push('--- stderr ---', truncate(err));
  if (!out && !err) lines.push('(no output)');
  return lines.join('\n');
}

function ok(text) {
  return { content: [{ type: 'text', text }] };
}

function fail(text) {
  return { content: [{ type: 'text', text }], isError: true };
}

function exeInfo(file) {
  try {
    const st = fs.statSync(file);
    return { exists: true, path: file, size: st.size, modified: st.mtime.toISOString() };
  } catch {
    return { exists: false, path: file };
  }
}

// Returns running peekpad.exe processes as [{ pid, memory }].
async function listPeekpad() {
  if (!IS_WIN) return [];
  const res = await runProcess('tasklist /FI "IMAGENAME eq peekpad.exe" /FO CSV /NH', {
    timeoutMs: 15000,
  });
  const procs = [];
  for (const line of res.stdout.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed.startsWith('"')) continue;
    const cells = trimmed
      .slice(1, -1)
      .split('","')
      .map((c) => c.trim());
    const pid = Number.parseInt(cells[1], 10);
    if (Number.isFinite(pid)) procs.push({ pid, memory: cells[4] || '' });
  }
  return procs;
}

function resolveCwd(cwd) {
  if (!cwd) return ROOT;
  return path.isAbsolute(cwd) ? cwd : path.resolve(ROOT, cwd);
}

function profileOf(input) {
  const profile = input && input.profile ? String(input.profile) : 'debug';
  if (profile !== 'debug' && profile !== 'release') {
    throw new Error(`profile must be "debug" or "release", got "${profile}"`);
  }
  return profile;
}

function timeoutOf(input, fallback) {
  const value = input && Number.isFinite(input.timeout_ms) ? input.timeout_ms : fallback;
  return Math.min(Math.max(value, 1000), 900000);
}

async function stopPeekpad() {
  if (!IS_WIN) return 'Not running on Windows; nothing to stop.';
  const before = await listPeekpad();
  if (before.length === 0) return 'peekpad.exe is not running.';
  const res = await runProcess('taskkill /IM peekpad.exe /F', { timeoutMs: 30000 });
  const after = await listPeekpad();
  const lines = [`Stopped ${before.length} peekpad.exe process(es) (pid ${before.map((p) => p.pid).join(', ')}).`];
  if (res.code !== 0 && res.stderr.trim()) lines.push(res.stderr.trim());
  lines.push(after.length === 0 ? 'No peekpad.exe is running now.' : `Still running: pid ${after.map((p) => p.pid).join(', ')}`);
  return lines.join('\n');
}

async function startPeekpad(input) {
  if (!IS_WIN) return fail('peekpad_start only works on Windows.');
  const profile = profileOf(input);
  const exe = EXES[profile];
  const info = exeInfo(exe);
  if (!info.exists) {
    return fail(`${exe} does not exist yet. Run peekpad_build with profile "${profile}" first.`);
  }
  const running = await listPeekpad();
  if (running.length > 0) {
    return ok(`peekpad.exe is already running (pid ${running.map((p) => p.pid).join(', ')}); left untouched.`);
  }
  const child = spawn(exe, [], { cwd: ROOT, detached: true, stdio: 'ignore' });
  child.on('error', (err) => log('start error:', err.message));
  child.unref();
  await new Promise((r) => setTimeout(r, 2000));
  const after = await listPeekpad();
  if (after.length === 0) {
    return fail(`Launched ${exe} (spawned pid ${child.pid}) but peekpad.exe was not running 2s later.`);
  }
  return ok(`Started ${path.relative(ROOT, exe)} (pid ${after.map((p) => p.pid).join(', ')}).`);
}

async function statusTool() {
  const procs = await listPeekpad();
  const report = {
    project_root: ROOT,
    platform: process.platform,
    running: procs,
    executables: {
      debug: exeInfo(EXES.debug),
      release: exeInfo(EXES.release),
    },
  };
  return ok(JSON.stringify(report, null, 2));
}

// ---------------------------------------------------------------------------
// Tool definitions
// ---------------------------------------------------------------------------

const PROFILE_SCHEMA = {
  type: 'string',
  enum: ['debug', 'release'],
  default: 'debug',
  description: 'Build profile: debug → target/debug/peekpad.exe, release → target/release/peekpad.exe.',
};

const TOOLS = [
  {
    name: 'run_command',
    description:
      'Run a shell command line (cmd.exe on Windows) on the Windows host and return exit code, stdout and stderr. ' +
      'Working directory defaults to the peekpad repo root. Commands run one at a time.',
    inputSchema: {
      type: 'object',
      properties: {
        command: { type: 'string', description: 'Command line to execute.' },
        cwd: {
          type: 'string',
          description: 'Working directory. Relative paths resolve against the repo root; default is the repo root.',
        },
        timeout_ms: {
          type: 'integer',
          minimum: 1000,
          maximum: 900000,
          default: 120000,
          description: 'Kill the process tree after this many milliseconds (default 120000).',
        },
      },
      required: ['command'],
      additionalProperties: false,
    },
    async handler(input) {
      if (!input || typeof input.command !== 'string' || !input.command.trim()) {
        return fail('command must be a non-empty string.');
      }
      const cwd = resolveCwd(input.cwd);
      let st;
      try {
        st = fs.statSync(cwd);
      } catch {
        return fail(`cwd does not exist: ${cwd}`);
      }
      if (!st.isDirectory()) return fail(`cwd is not a directory: ${cwd}`);
      const res = await runProcess(input.command, { cwd, timeoutMs: timeoutOf(input, 120000) });
      const text = formatRun(res);
      return res.code === 0 && !res.timedOut ? ok(text) : fail(text);
    },
  },
  {
    name: 'peekpad_build',
    description:
      'Build the peekpad app with cargo (cargo build -p peekpad [--release]) in the repo root. ' +
      'Long builds are allowed; default timeout 10 minutes.',
    inputSchema: {
      type: 'object',
      properties: {
        profile: PROFILE_SCHEMA,
        timeout_ms: { type: 'integer', minimum: 1000, maximum: 900000, default: 600000 },
      },
      additionalProperties: false,
    },
    async handler(input) {
      const profile = profileOf(input);
      const cmd = `cargo build -p peekpad${profile === 'release' ? ' --release' : ''}`;
      const res = await runProcess(cmd, {
        timeoutMs: timeoutOf(input, 600000),
        env: { CARGO_TERM_COLOR: 'never' },
      });
      const text = `$ ${cmd}\n${formatRun(res)}`;
      return res.code === 0 && !res.timedOut ? ok(text) : fail(text);
    },
  },
  {
    name: 'peekpad_test',
    description:
      'Run cargo test in the repo root (default: cargo test --workspace). Pass `args` to narrow or extend, ' +
      'e.g. "-p peekpad", "-p peekpad-excel profile_switch -- --ignored --nocapture".',
    inputSchema: {
      type: 'object',
      properties: {
        args: { type: 'string', default: '--workspace', description: 'Arguments appended to `cargo test`.' },
        timeout_ms: { type: 'integer', minimum: 1000, maximum: 900000, default: 600000 },
      },
      additionalProperties: false,
    },
    async handler(input) {
      const args = input && typeof input.args === 'string' ? input.args.trim() : '--workspace';
      const cmd = `cargo test ${args}`.trim();
      const res = await runProcess(cmd, {
        timeoutMs: timeoutOf(input, 600000),
        env: { CARGO_TERM_COLOR: 'never' },
      });
      const text = `$ ${cmd}\n${formatRun(res)}`;
      return res.code === 0 && !res.timedOut ? ok(text) : fail(text);
    },
  },
  {
    name: 'peekpad_status',
    description:
      'Report whether peekpad.exe is running, and whether the debug/release executables exist (size and build time).',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
    async handler() {
      return statusTool();
    },
  },
  {
    name: 'peekpad_stop',
    description: 'Close all running peekpad.exe processes (taskkill /IM peekpad.exe /F). Safe when nothing is running.',
    inputSchema: { type: 'object', properties: {}, additionalProperties: false },
    async handler() {
      return ok(await stopPeekpad());
    },
  },
  {
    name: 'peekpad_start',
    description:
      'Start target/<profile>/peekpad.exe detached (visible on the desktop) if it is not already running. ' +
      'Does not close an existing instance; use peekpad_restart for that.',
    inputSchema: { type: 'object', properties: { profile: PROFILE_SCHEMA }, additionalProperties: false },
    async handler(input) {
      return startPeekpad(input);
    },
  },
  {
    name: 'peekpad_restart',
    description: 'Stop any running peekpad.exe, then start target/<profile>/peekpad.exe again.',
    inputSchema: { type: 'object', properties: { profile: PROFILE_SCHEMA }, additionalProperties: false },
    async handler(input) {
      const profile = profileOf(input);
      const stopped = await stopPeekpad();
      const started = await startPeekpad({ profile });
      const startedText = started.content.map((c) => c.text).join('\n');
      return started.isError ? fail(`${stopped}\n${startedText}`) : ok(`${stopped}\n${startedText}`);
    },
  },
];

const TOOL_BY_NAME = new Map(TOOLS.map((t) => [t.name, t]));

// ---------------------------------------------------------------------------
// MCP JSON-RPC over stdio
// ---------------------------------------------------------------------------

function send(message) {
  process.stdout.write(`${JSON.stringify(message)}\n`);
}

function sendResult(id, result) {
  send({ jsonrpc: '2.0', id, result });
}

function sendError(id, code, message) {
  send({ jsonrpc: '2.0', id, error: { code, message } });
}

async function handleRequest(msg) {
  const { id, method, params } = msg;
  if (method === 'initialize') {
    const protocolVersion =
      params && typeof params.protocolVersion === 'string' ? params.protocolVersion : DEFAULT_PROTOCOL;
    sendResult(id, {
      protocolVersion,
      capabilities: { tools: { listChanged: false } },
      serverInfo: { name: SERVER_NAME, version: SERVER_VERSION },
      instructions:
        'Build, test, start and stop Peekpad on this Windows machine. Commands run in the peekpad repo root. ' +
        'Before rebuilding while peekpad.exe is running, call peekpad_stop; after the build call peekpad_start or peekpad_restart.',
    });
    return;
  }
  if (method === 'ping') {
    sendResult(id, {});
    return;
  }
  if (method === 'tools/list') {
    sendResult(id, {
      tools: TOOLS.map((t) => ({ name: t.name, description: t.description, inputSchema: t.inputSchema })),
    });
    return;
  }
  if (method === 'tools/call') {
    const name = params && params.name;
    const tool = TOOL_BY_NAME.get(name);
    if (!tool) {
      sendResult(id, fail(`Unknown tool: ${name}`));
      return;
    }
    const input = params && params.arguments && typeof params.arguments === 'object' ? params.arguments : {};
    try {
      const result = await enqueue(() => tool.handler(input));
      sendResult(id, result);
    } catch (err) {
      log('tool error:', name, err && err.stack ? err.stack : String(err));
      sendResult(id, fail(`Error running ${name}: ${err && err.message ? err.message : String(err)}`));
    }
    return;
  }
  sendError(id, -32601, `Method not found: ${method}`);
}

function handleMessage(msg) {
  if (!msg || typeof msg !== 'object') return;
  if (Array.isArray(msg)) {
    for (const item of msg) handleMessage(item);
    return;
  }
  // Notifications have no id and never receive a response.
  if (msg.id === undefined || msg.id === null) {
    if (msg.method === 'notifications/initialized') log('client initialized');
    return;
  }
  if (typeof msg.method !== 'string') {
    if ('result' in msg || 'error' in msg) return; // response to a server request; none sent
    sendError(msg.id, -32600, 'Invalid Request');
    return;
  }
  Promise.resolve(handleRequest(msg)).catch((err) => {
    log('request error:', err && err.stack ? err.stack : String(err));
    sendError(msg.id, -32603, err && err.message ? err.message : String(err));
  });
}

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on('line', (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;
  let msg;
  try {
    msg = JSON.parse(trimmed);
  } catch (err) {
    sendError(null, -32700, `Parse error: ${err.message}`);
    return;
  }
  handleMessage(msg);
});
rl.on('close', () => {
  chain.finally(() => process.exit(0));
});

process.on('uncaughtException', (err) => {
  log('uncaught exception:', err && err.stack ? err.stack : String(err));
});
process.on('unhandledRejection', (err) => {
  log('unhandled rejection:', err && err.stack ? err.stack : String(err));
});

log(`started (root=${ROOT}, platform=${process.platform}, pid=${process.pid})`);
