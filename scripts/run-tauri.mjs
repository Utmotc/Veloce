import { spawn } from 'node:child_process';
import os from 'node:os';
import path from 'node:path';

const args = process.argv.slice(2);
const cwd = process.cwd();
const env = { ...process.env };

// MSVC cl.exe fails with D8050 if CARGO_TARGET_DIR contains non-ASCII characters (e.g. Chinese folder names)
const hasNonAscii = /[^\x00-\x7F]/.test(cwd);
if (process.platform === 'win32' && hasNonAscii && !env.CARGO_TARGET_DIR) {
  const localAppData = env.LOCALAPPDATA || path.join(os.homedir(), 'AppData', 'Local');
  env.CARGO_TARGET_DIR = path.join(localAppData, 'veloce-target');
}

const isWin = process.platform === 'win32';
const bin = isWin ? 'npx.cmd' : 'npx';
const child = spawn(bin, ['tauri', ...args], {
  stdio: 'inherit',
  env,
  shell: isWin,
});

child.on('exit', (code) => {
  process.exit(code ?? 0);
});
