import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { cp, mkdir, mkdtemp, readFile, rm, stat, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { assemblePackage } from './assemble-package.mjs';

for (const target of ['aarch64-apple-darwin', 'x86_64-unknown-linux-gnu']) {
  test(`assemble only the ${target} Backend`, async () => {
    const projectRoot = await mkdtemp(join(tmpdir(), 'emojart-assemble-'));
    try {
      for (const file of ['cloudless.package.json', 'ui-contract.json']) {
        await cp(new URL(`../${file}`, import.meta.url), join(projectRoot, file));
      }
      await mkdir(join(projectRoot, 'ui/dist'), { recursive: true });
      await writeFile(join(projectRoot, 'ui/dist/index.js'), 'export function mount() {}');
      const backendSource = join(projectRoot, 'built-native');
      await writeFile(backendSource, target);
      const out = await assemblePackage({ projectRoot, target, backendSource });
      const manifest = JSON.parse(await readFile(join(out, 'cloudless.package.json')));
      assert.equal(manifest.backends.length, 1);
      const [entry] = manifest.backends;
      assert.equal(entry.target, target);
      assert.equal(entry.path, `backend/cloudless-generated-package-backend-${target}`);
      const path = join(out, entry.path);
      const bytes = await readFile(path);
      assert.equal(bytes.toString(), target);
      assert.equal(entry.size, bytes.length);
      assert.equal(entry.sha256, createHash('sha256').update(bytes).digest('hex'));
      assert.equal((await stat(path)).mode & 0o777, 0o700);
    } finally { await rm(projectRoot, { recursive: true, force: true }); }
  });
}
