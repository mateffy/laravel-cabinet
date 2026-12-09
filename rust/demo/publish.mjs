#!/usr/bin/env node
// Builds the demo into the website in ../../website: the page goes to website/demo/, and the service worker
// and its host document to the root of website/. Build the bundle of the example app first:
//
//   cd example && npm run build && npx laravel-rust-wasm build --out ../demo/public/bundle
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, rmSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const demo = dirname(fileURLToPath(import.meta.url));
const docs = join(demo, '../../website');
if (!existsSync(join(demo, 'public/bundle/app.wasm'))) {
    console.error('Build the bundle first: cd example && npx laravel-rust-wasm build --out ../demo/public/bundle');
    process.exit(1);
}

execFileSync('npx', ['vite', 'build'], { cwd: demo, stdio: 'inherit' });
rmSync(join(docs, 'demo'), { recursive: true, force: true });
cpSync(join(demo, 'dist'), join(docs, 'demo'), { recursive: true });
cpSync(join(demo, 'dist-root'), docs, { recursive: true });
console.log(`Published the demo to ${join(docs, 'demo')}.`);
