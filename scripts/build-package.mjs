import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
import { assemblePackage } from './assemble-package.mjs';

const projectRoot = fileURLToPath(new URL('../', import.meta.url));
const cwd = projectRoot;
const target = /^host: (\S+)$/m.exec(execFileSync(process.env.RUSTC || 'rustc', ['-vV'], { cwd, encoding: 'utf8' }))?.[1];
const manifest = JSON.parse(await readFile(join(cwd, 'cloudless.package.json'), 'utf8'));
if (!manifest.backends.some((entry) => entry.target === target)) throw new Error(`Unsupported native Backend target: ${target}`);
// Pin the target even when Cargo has a default cross-compilation target configured.
const name = 'cloudless-generated-package-backend';
execFileSync('cargo', ['build', '--locked', '--release', '--target', target, '--bin', name], { cwd, stdio: 'inherit' });
const metadata = JSON.parse(execFileSync('cargo', ['metadata', '--locked', '--format-version', '1', '--no-deps'], { cwd, encoding: 'utf8' }));
execFileSync('npm', ['--workspace', 'generated-package-ui', 'run', 'build'], { cwd, stdio: 'inherit' });
console.log(await assemblePackage({ projectRoot, target, backendSource: join(metadata.target_directory, target, 'release', name) }));
