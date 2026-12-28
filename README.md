# Build your first Cloudless Package: Emojart

This repository holds a tutorial and the Package it builds.

- **[TUTORIAL.md](TUTORIAL.md)** guides you through building your first [Cloudless](https://github.com/don-smith/cloudless) Package with a coding agent. You build Emojart, an emoji pattern generator with a Rust Backend and a TypeScript UI, then register it as a Personal Package in your own Cloudless Installation.
- **The rest of this repository** is Emojart as built by following the tutorial. Use it as a reference when your own result differs, or build and register it directly.

This Emojart was built with an earlier Package foundation (template version `1`). If you follow the tutorial today, `create-package` generates the current foundation, so your project's scaffolding differs from this one in places. The Package concepts and steps are the same.

The rest of this README describes the Emojart project, `team.cloudless.emojart`.

## Build and check

Run these commands from this project, not from the Cloudless checkout:

```sh
npm ci
npm run typecheck
npm run lint
npm test
npm run build
```

`npm run build` selects the native Rust target (`aarch64-apple-darwin` or `x86_64-unknown-linux-gnu`), compiles the Backend and UI and assembles `dist/team.cloudless.emojart/`, including final sizes, lowercase SHA-256 digests, and restricted file modes. The generated manifest is request-only and declares no capabilities, assets, subscriptions, networking, Workspace enablement, sharing, or collaboration.

## Authoring provenance

This project was generated from foundation template version `1`. It records Package Process Protocol `1.0` and UI host version `1` in `cloudless-authoring.json`. The Rust and TypeScript SDK sources under `vendor/cloudless/` are copied from the creating Cloudless checkout, with their license metadata and source notices preserved. Their dependencies are explicit and locked in `Cargo.lock` and `package-lock.json`.

There is no supported in-place SDK upgrade yet. Fixes to Cloudless SDK source do not reach this generated copy automatically; regenerate from a compatible checkout when the authoring policy instructs you to do so.

## Source and policy boundaries

The generated Package is intended to be registered as an installation-local `Local` Package. Source kind is separate from Package Trust and does not grant Workspace enablement, synchronization, sharing, networking, or collaboration. The application builder, not this project, owns bundled Package metadata.
