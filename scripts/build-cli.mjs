import { spawnSync } from 'node:child_process';
import { chmodSync, copyFileSync, mkdirSync, rmSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const stage = path.join(root, 'src-tauri/target/cli-bundle');
mkdirSync(stage, { recursive: true });
for (const name of ['config-center-cli', 'config-center-cli.exe']) rmSync(path.join(stage, name), { force: true });

const args = ['build', '--manifest-path', 'src-tauri/Cargo.toml', '--locked', '--release', '--bin', 'config-center-cli', '--message-format=json-render-diagnostics'];
const target = process.env.TAURI_ENV_TARGET_TRIPLE || process.env.CARGO_BUILD_TARGET;
if (target) args.push('--target', target);
const build = spawnSync('cargo', args, { cwd: root, encoding: 'utf8', stdio: ['inherit', 'pipe', 'inherit'], maxBuffer: 16 * 1024 * 1024 });
if (build.error) throw build.error;
const records = build.stdout.trim().split(/\r?\n/).filter(Boolean).map(line => JSON.parse(line));
for (const item of records) if (item.reason === 'compiler-message' && item.message.rendered) process.stderr.write(item.message.rendered);
if (build.status !== 0) process.exit(build.status ?? 1);
const artifact = records.findLast(item => item.reason === 'compiler-artifact' && item.target.name === 'config-center-cli' && item.executable);
if (!artifact) throw new Error('Cargo did not produce config-center-cli; CLI staging aborted.');
const destination = path.join(stage, path.basename(artifact.executable));
copyFileSync(artifact.executable, destination);
if (!destination.endsWith('.exe')) chmodSync(destination, 0o755);
console.log(`CLI bundle resource: ${destination}`);
