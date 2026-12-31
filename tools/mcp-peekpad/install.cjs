#!/usr/bin/env node
// Registers this folder's MCP server in Claude Desktop's claude_desktop_config.json.
// Run on the Windows machine that runs Claude Desktop:
//   node tools\mcp-peekpad\install.cjs
// or double-click install.cmd.
//
// The app keeps its config inside its own application-data folder, which other
// tools cannot edit, so this script has to be run on the machine itself.

'use strict';

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const SERVER_NAME = 'peekpad-local';
const SERVER_PATH = path.join(__dirname, 'server.cjs');

function fail(message) {
  console.error(`ERROR: ${message}`);
  process.exit(1);
}

function parseArgs(argv) {
  const out = { config: null };
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--config') out.config = argv[++i] || null;
    else if (argv[i] === '--help' || argv[i] === '-h') out.help = true;
  }
  return out;
}

// Candidate config locations, most specific first. Claude Desktop on 3P keeps
// its data in %LOCALAPPDATA%\Claude-3p (older builds used %APPDATA%\Claude-3p).
function candidateConfigs() {
  const local = process.env.LOCALAPPDATA || '';
  const roaming = process.env.APPDATA || '';
  const list = [];
  if (local) list.push(path.join(local, 'Claude-3p', 'claude_desktop_config.json'));
  if (roaming) {
    list.push(path.join(roaming, 'Claude-3p', 'claude_desktop_config.json'));
    list.push(path.join(roaming, 'Claude', 'claude_desktop_config.json'));
  }
  return list;
}

function chooseConfig(explicit) {
  if (explicit) return path.resolve(explicit);
  const candidates = candidateConfigs();
  if (candidates.length === 0) fail('neither LOCALAPPDATA nor APPDATA is set; pass --config <path>.');
  const existing = candidates.find((p) => fs.existsSync(p));
  return existing || candidates[0];
}

function detectRunningClaude() {
  if (process.platform !== 'win32') return [];
  const res = spawnSync('tasklist', ['/FO', 'CSV', '/NH'], {
    encoding: 'utf8',
    windowsHide: true,
    timeout: 15000,
  });
  if (res.status !== 0 || !res.stdout) return [];
  const names = new Set();
  for (const line of res.stdout.split(/\r?\n/)) {
    const m = /^"([^"]+)"/.exec(line.trim());
    if (m && /^claude/i.test(m[1])) names.add(m[1]);
  }
  return [...names];
}

function main() {
  const args = parseArgs(process.argv.slice(2));
  if (args.help) {
    console.log('Usage: node install.cjs [--config <path to claude_desktop_config.json>]');
    return;
  }
  if (!fs.existsSync(SERVER_PATH)) fail(`server.cjs not found next to install.cjs: ${SERVER_PATH}`);

  const configPath = chooseConfig(args.config);
  const nodePath = process.execPath;
  if (process.platform === 'win32' && /node\.exe$/i.test(nodePath) === false) {
    console.warn(`WARNING: node executable has an unexpected name: ${nodePath}`);
  }

  let config = {};
  if (fs.existsSync(configPath)) {
    const raw = fs.readFileSync(configPath, 'utf8').replace(/^\uFEFF/, '');
    if (raw.trim()) {
      try {
        config = JSON.parse(raw);
      } catch (err) {
        fail(`${configPath} is not valid JSON (${err.message}); not touching it. Fix or delete it, then rerun.`);
      }
      if (config === null || typeof config !== 'object' || Array.isArray(config)) {
        fail(`${configPath} does not contain a JSON object; not touching it.`);
      }
    }
    fs.copyFileSync(configPath, `${configPath}.bak`);
    console.log(`Backup written: ${configPath}.bak`);
  } else {
    fs.mkdirSync(path.dirname(configPath), { recursive: true });
  }

  if (config.mcpServers === undefined || config.mcpServers === null) config.mcpServers = {};
  if (typeof config.mcpServers !== 'object' || Array.isArray(config.mcpServers)) {
    fail(`"mcpServers" in ${configPath} is not an object; not touching it.`);
  }
  config.mcpServers[SERVER_NAME] = { command: nodePath, args: [SERVER_PATH] };

  fs.writeFileSync(configPath, `${JSON.stringify(config, null, 2)}\n`, 'utf8');
  console.log(`Updated: ${configPath}`);
  console.log(`  mcpServers.${SERVER_NAME}.command = ${nodePath}`);
  console.log(`  mcpServers.${SERVER_NAME}.args[0] = ${SERVER_PATH}`);

  const running = detectRunningClaude();
  console.log('');
  if (running.length > 0) {
    console.log(`NOTE: Claude appears to be running (${running.join(', ')}). Fully quit it (including the tray icon)`);
    console.log('and start it again so the new server is loaded; otherwise the config may be overwritten on exit.');
  } else {
    console.log('Next: start Claude Desktop again; the peekpad-local tools should then be available.');
  }
}

main();
