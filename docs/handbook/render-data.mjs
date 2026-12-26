// Run the data table generators from npm on Windows, macOS and Linux.
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const scripts = ['odf_data.py', 'asset_data.py'].map((name) => fileURLToPath(new URL(`../../tools/${name}`, import.meta.url)));
const candidates = process.platform === 'win32'
  ? [['py', '-3'], ['python'], ['python3']]
  : [['python3'], ['python']];
for (const [command, ...args] of candidates) {
  for (const script of scripts) {
    const result = spawnSync(command, [...args, script, 'render'], { stdio: 'inherit' });
    if (result.error?.code === 'ENOENT') break; // no such command: try the next one
    if (result.error) throw result.error;
    if (result.status !== 0) process.exit(result.status ?? 1);
    if (script === scripts.at(-1)) process.exit(0);
  }
}
console.error('Install Python 3.11 or later and put it on PATH to build the handbook.');
process.exit(1);
