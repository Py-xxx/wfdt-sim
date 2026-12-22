// Build Dummy Thicc on Windows: the desktop app's installer, plus thicc and thicc-mcp
// (the CLI and Claude's MCP server), all from the code in this folder.
//
//   build.cmd    asks whether to pull, builds, replaces the old installer,
//                then offers to install it and to start it
//
// Every run deletes the previous installer first, so the one left in
// target\release\bundle\nsis is always this build's.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import path from 'node:path';
import { createInterface } from 'node:readline/promises';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const appDir = path.join(root, 'app');
const onWindows = process.platform === 'win32';
const exeSuffix = onWindows ? '.exe' : '';
const RELEASE = path.join(root, 'target', 'release');
const BUNDLE_DIR = path.join(RELEASE, 'bundle', 'nsis');
const APP_EXE = path.join(RELEASE, `dummythicc-app${exeSuffix}`);
const DB = path.join(root, 'data', 'wfsim.db');

class ScriptError extends Error {}

function step(title) {
  console.log(`\n=== ${title} ===`);
}

/** Runs a command (in the repo root unless `cwd`), returning trimmed output when `capture`. */
function run(command, args, { capture = false, cwd = root, allowFail = false } = {}) {
  // npm and npx are .cmd shims on Windows, which only cmd.exe can start. Everything else is a
  // real executable and is started directly, so arguments with spaces arrive intact.
  const shim = onWindows && ['npm', 'npx'].includes(command);
  const [file, argv] = shim ? ['cmd.exe', ['/d', '/s', '/c', command, ...args]] : [command, args];
  const result = spawnSync(file, argv, {
    cwd,
    encoding: 'utf8',
    stdio: capture ? ['ignore', 'pipe', 'pipe'] : 'inherit',
  });
  if (result.error) {
    if (allowFail) return null;
    throw new ScriptError(`Could not run "${command}". Is it installed and on your PATH?`);
  }
  if (result.status !== 0) {
    if (allowFail) return null;
    const detail = capture ? `\n${result.stderr.trim()}` : '';
    throw new ScriptError(`"${command} ${args.join(' ')}" failed.${detail}`);
  }
  return capture ? result.stdout.trim() : '';
}

function requireTools(tools) {
  const missing = tools.filter((tool) => run(tool, ['--version'], { capture: true, allowFail: true }) === null);
  if (missing.length > 0) {
    throw new ScriptError(
      `Not found: ${missing.join(', ')}. Install them (see GUIDE.md), then open a NEW terminal so PATH updates.`,
    );
  }
}

/**
 * Restores tracked files whose only change is line endings (a build can rewrite a file with
 * LF, and git on Windows then lists it as modified), so they can't block `git pull`. A file
 * is restored only when git hashes it to the committed content, so no real edit is lost.
 */
function clearLineEndingNoise() {
  const hash = (args) => run('git', args, { capture: true, allowFail: true });
  const status = run('git', ['status', '--porcelain', '--untracked-files=no'], { capture: true });
  for (const line of status.split('\n').filter(Boolean)) {
    const file = /^\s*M+\s+(.+)$/.exec(line)?.[1];
    if (!file) continue;
    const committed = hash(['rev-parse', `HEAD:${file}`]);
    const same =
      committed !== null &&
      hash(['rev-parse', `:${file}`]) === committed &&
      hash(['hash-object', `--path=${file}`, file]) === committed;
    if (same) run('git', ['checkout', '--', file]);
  }
}

let pipedAnswers;
async function ask(prompt) {
  // Piped input (for testing the script) is read up front; a terminal is asked live.
  if (!process.stdin.isTTY) {
    pipedAnswers ??= readFileSync(0, 'utf8').split(/\r?\n/);
    const answer = (pipedAnswers.shift() ?? '').trim();
    console.log(`${prompt}${answer}`);
    return answer;
  }
  const reader = createInterface({ input: process.stdin, output: process.stdout });
  const answer = await reader.question(prompt);
  reader.close();
  return answer.trim();
}

async function confirm(prompt) {
  return (await ask(`${prompt} (y/n) `)).toLowerCase().startsWith('y');
}

/** Image names of these programs that are running now (Windows only). */
function running(names) {
  if (!onWindows) return [];
  const list = run('tasklist', ['/NH', '/FO', 'CSV'], { capture: true, allowFail: true })?.toLowerCase() ?? '';
  return names.filter((name) => list.includes(`"${name.toLowerCase()}"`));
}

/** The installed app: the installer puts it in %LOCALAPPDATA%\Dummy Thicc for the current user. */
function installedExe() {
  const dir = path.join(process.env.LOCALAPPDATA ?? '', 'Dummy Thicc');
  if (!existsSync(dir)) return null;
  const name = readdirSync(dir).find(
    (file) => file.toLowerCase().endsWith('.exe') && !file.toLowerCase().startsWith('uninstall'),
  );
  return name ? path.join(dir, name) : null;
}

function start(exe) {
  // Started from the repo root so it finds data\wfsim.db straight away.
  spawn(exe, [], { cwd: root, detached: true, stdio: 'ignore' }).unref();
}

async function main() {
  requireTools(['git', 'node', 'npm', 'cargo']);

  // A running copy holds its .exe open, and the build fails at the very end when it tries to
  // replace it. thicc-mcp.exe runs while a Claude session has the dummy-thicc tools loaded.
  const busy = running(['dummythicc-app.exe', 'Dummy Thicc.exe', 'thicc-mcp.exe', 'thicc.exe']);
  if (busy.length > 0) {
    throw new ScriptError(
      `Still running: ${busy.join(', ')}. Close Dummy Thicc and any Claude session using its tools, then run this again.`,
    );
  }

  if (await confirm('Pull the latest code first?')) {
    step('Pulling the latest code');
    clearLineEndingNoise();
    // --autostash: local edits are set aside and put back, never discarded.
    run('git', ['pull', '--ff-only', '--autostash']);
  }
  console.log(`Building: ${run('git', ['log', '-1', '--format=%h %s'], { capture: true })}`);

  step('Installing app dependencies');
  run('npm', ['ci', '--no-audit', '--no-fund'], { cwd: appDir });

  step('Building thicc and thicc-mcp (the first build takes several minutes)');
  run('cargo', ['build', '--release', '-p', 'wf-cli', '-p', 'wf-mcp']);

  if (!existsSync(DB)) {
    console.log(`\nNo game database yet (${DB}).`);
    if (await confirm('Import the game data now? Needs internet, takes a few minutes.')) {
      step('Importing game data (thicc sync --wiki)');
      run(path.join(RELEASE, `thicc${exeSuffix}`), ['sync', '--wiki']);
    } else {
      console.log('Skipped. Run "target\\release\\thicc.exe sync --wiki" before using the app.');
    }
  }

  let installer = null;
  if (onWindows) {
    // Never leave an older installer where this one should be.
    rmSync(BUNDLE_DIR, { recursive: true, force: true });
    step('Building the app installer');
    run('npx', ['tauri', 'build', '--bundles', 'nsis'], { cwd: appDir });
    const name = existsSync(BUNDLE_DIR)
      ? readdirSync(BUNDLE_DIR).find((file) => file.toLowerCase().endsWith('-setup.exe'))
      : undefined;
    if (!name) throw new ScriptError(`The build finished but no installer is in ${BUNDLE_DIR}.`);
    installer = path.join(BUNDLE_DIR, name);
  } else {
    step('Building the app');
    run('npx', ['tauri', 'build', '--no-bundle'], { cwd: appDir });
  }
  if (!existsSync(APP_EXE)) throw new ScriptError(`The build finished but ${APP_EXE} is missing.`);

  step('Done');
  console.log(`Installer: ${installer ?? '(none, not on Windows)'}`);
  console.log(`App:       ${APP_EXE}`);
  console.log(`CLI:       ${path.join(RELEASE, `thicc${exeSuffix}`)}`);
  console.log(`MCP:       ${path.join(RELEASE, `thicc-mcp${exeSuffix}`)}`);

  if (installer && (await confirm('Install it now? It replaces the installed Dummy Thicc.'))) {
    step('Installing');
    // /P is the installer's passive mode: a progress bar only, and it installs over the same
    // version instead of asking whether to reinstall.
    const result = spawnSync(installer, ['/P'], { stdio: 'inherit' });
    if (result.error || result.status !== 0) {
      throw new ScriptError(`The installer did not finish. Run it yourself: ${installer}`);
    }
    const installed = installedExe();
    if (!installed) {
      console.log('Installed. Start Dummy Thicc from the Start menu.');
      return;
    }
    if (await confirm('Installed. Start it now?')) start(installed);
    return;
  }

  if (await confirm('Start it without installing?')) start(APP_EXE);
}

main().catch((error) => {
  console.error(`\nSTOPPED: ${error instanceof ScriptError ? error.message : error.stack}`);
  process.exitCode = 1;
});
