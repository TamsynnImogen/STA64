// Run the same generator from npm on Windows, macOS and Linux.
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('../../tools/odf_data.py', import.meta.url));
const candidates = process.platform === 'win32'
  ? [['py', '-3'], ['python'], ['python3']]
  : [['python3'], ['python']];
for (const [command, ...args] of candidates) {
  const result = spawnSync(command, [...args, script, 'render'], { stdio: 'inherit' });
  if (result.error?.code === 'ENOENT') continue;
  if (result.error) throw result.error;
  process.exit(result.status ?? 1);
}
console.error('Install Python 3.11 or later and put it on PATH to build the handbook.');
process.exit(1);
