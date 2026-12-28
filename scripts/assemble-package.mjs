import { createHash } from "node:crypto";
import { chmod, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";

export async function assemblePackage({ projectRoot, target, backendSource }) {
  const manifestFile = join(projectRoot, "cloudless.package.json");
  const manifest = JSON.parse(await readFile(manifestFile, "utf8"));
  const entry = manifest.backends.find((candidate) => candidate.target === target);
  if (!entry) throw new Error(`Unsupported Backend target: ${target}`);
  manifest.backends = [entry];
  const uiSource = join(projectRoot, "ui/dist/index.js");
  const contractSource = join(projectRoot, "ui-contract.json");
  const destination = join(projectRoot, "dist", manifest.identity);
  const backendPath = manifest.backends[0].path;
  const backend = await readFile(backendSource);
  const ui = await readFile(uiSource);
  const contract = await readFile(contractSource);
  manifest.backends[0].size = backend.length;
  manifest.backends[0].sha256 = digest(backend);
  manifest.ui.entrypoint.size = ui.length;
  manifest.ui.entrypoint.sha256 = digest(ui);
  manifest.ui.contract.sha256 = digest(contract);

  await rm(destination, { recursive: true, force: true });
  await mkdir(join(destination, "backend"), { recursive: true, mode: 0o700 });
  await mkdir(join(destination, "ui"), { recursive: true, mode: 0o700 });
  await writeFile(join(destination, backendPath), backend, { mode: 0o700 });
  await chmod(join(destination, backendPath), 0o700);
  await writeFile(join(destination, manifest.ui.entrypoint.path), ui, { mode: 0o600 });
  await writeFile(join(destination, manifest.ui.contract.path), contract, { mode: 0o600 });
  await writeFile(join(destination, "cloudless.package.json"), `${JSON.stringify(manifest, null, 2)}\n`, { mode: 0o600 });
  return destination;
}

function digest(bytes) {
  return createHash("sha256").update(bytes).digest("hex");
}
