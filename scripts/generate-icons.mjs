import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const output = path.join(root, 'src-tauri/target/icon-build');
const icons = path.join(root, 'src-tauri/icons');
const generated = spawnSync(process.execPath, ['node_modules/@tauri-apps/cli/tauri.js', 'icon', 'scripts/app-icon.svg', '--output', output], { cwd: root, stdio: 'inherit' });
if (generated.error) throw generated.error;
if (generated.status !== 0) process.exit(generated.status ?? 1);
mkdirSync(icons, { recursive: true });
for (const file of ['icon.png', 'icon.ico', 'icon.icns']) copyFileSync(path.join(output, file), path.join(icons, file));
copyFileSync(path.join(root, 'scripts/app-icon.svg'), path.join(root, 'public/conf.svg'));
