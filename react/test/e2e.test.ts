// @vitest-environment node
import { type ChildProcess, spawn, spawnSync } from 'node:child_process';
import { mkdtemp, rm } from 'node:fs/promises';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { JSDOM } from 'jsdom';
import { createElement } from 'react';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';
import { createClient, type CabinetClient } from '../src/client';

/**
 * The real end-to-end test. It builds and starts the Rust demo app with its own SQLite database
 * and storage in a temporary directory, then drives it with the real client over TCP: fetch for
 * the API calls and XMLHttpRequest for the upload. The components render against the same server.
 *
 * The file runs in the `node` environment because jsdom refuses cross-origin XMLHttpRequest. It
 * builds its own JSDOM with the server's origin, so the browser is same-origin like a real one.
 * The session cookie is HttpOnly, so the fetch calls take the cookies from the JSDOM cookie jar.
 */
const domGlobals = [
  'window',
  'document',
  'navigator',
  'location',
  'history',
  'File',
  'Blob',
  'FormData',
  'XMLHttpRequest',
  'DOMException',
  'Event',
  'CustomEvent',
  'MouseEvent',
  'KeyboardEvent',
  'PointerEvent',
  'ClipboardEvent',
  'Node',
  'Element',
  'HTMLElement',
  'HTMLInputElement',
  'HTMLTextAreaElement',
  'SVGElement',
  'MutationObserver',
  'getComputedStyle',
  'requestAnimationFrame',
  'cancelAnimationFrame',
  'Image',
  'CSSStyleDeclaration',
] as const;

/** 1×1 transparent PNG. */
const pixel = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
const png = () => new Uint8Array(Buffer.from(pixel, 'base64'));

let server: ChildProcess | null = null;
let serverLog = '';
let dom: JSDOM | null = null;
let directory = '';
let origin = '';
let client: CabinetClient;
let rtl: typeof import('@testing-library/react');
let contextModule: typeof import('../src/context');
let browserModule: typeof import('../src/FileBrowser');

beforeAll(async () => {
  const example = fileURLToPath(new URL('../../rust/example/', import.meta.url));
  const binary = join(example, 'target', 'debug', process.platform === 'win32' ? 'cabinet-demo.exe' : 'cabinet-demo');

  const build = spawnSync('cargo', ['build', '--quiet'], { cwd: example, encoding: 'utf8' });
  if (build.error) throw build.error;
  if (build.status !== 0) throw new Error(`cargo build failed:\n${build.stdout}\n${build.stderr}`);

  directory = await mkdtemp(join(tmpdir(), 'cabinet-e2e-'));
  const port = await freePort();
  origin = `http://127.0.0.1:${port}`;
  const env = {
    ...process.env,
    APP_ENV: 'local',
    APP_DEBUG: 'true',
    APP_BASE_PATH: directory,
    APP_URL: origin,
    DB_CONNECTION: 'sqlite',
    DATABASE_URL: `sqlite://${directory}/database.sqlite?mode=rwc`,
    SESSION_DRIVER: 'database',
    CACHE_STORE: 'database',
    QUEUE_CONNECTION: 'sync',
    BROADCAST_CONNECTION: 'discard',
    MAIL_MAILER: 'log',
  };

  const migrate = spawnSync(binary, ['migrate:fresh', '--seed', '--force'], { cwd: example, env, encoding: 'utf8' });
  if (migrate.status !== 0) throw new Error(`migrate:fresh --seed failed:\n${migrate.stdout}\n${migrate.stderr}`);

  server = spawn(binary, ['serve', '--host', '127.0.0.1', '--port', String(port)], { cwd: example, env });
  server.stdout?.on('data', (chunk: Buffer) => (serverLog += chunk.toString()));
  server.stderr?.on('data', (chunk: Buffer) => (serverLog += chunk.toString()));
  await waitForServer();

  dom = new JSDOM('<!doctype html><html><body></body></html>', { url: `${origin}/`, pretendToBeVisual: true });
  installDom(dom);

  const headers = {};
  Object.defineProperty(headers, 'Cookie', { enumerable: true, get: () => dom?.cookieJar.getCookieStringSync(origin) ?? '' });
  client = createClient({ prefix: `${origin}/cabinet`, headers });

  // The browser gets its session and its XSRF token the way a page does: a same-origin request.
  await primeCookies();

  rtl = await import('@testing-library/react');
  contextModule = await import('../src/context');
  browserModule = await import('../src/FileBrowser');
}, 900_000);

afterEach(() => rtl?.cleanup());

afterAll(async () => {
  await stopServer();
  dom?.window.close();
  if (directory) await rm(directory, { recursive: true, force: true });
});

describe('the real backend', () => {
  it(
    'lists a folder, uploads a PNG, reads the bytes back, renames, and deletes',
    async () => {
      const listing = await client.list('contacts/1');
      expect(listing.folder.label).toBe('Acme Corp');
      expect(listing.rules).toMatchObject({ accepts: [], sources: [], max_bytes: null, single: false, variants: [] });
      expect(listing.actions.some((action) => action.name === 'rename')).toBe(true);

      const progress: number[] = [];
      const bytes = png();
      const stored = await client.upload('contacts/1', new File([bytes], 'e2e-api.png', { type: 'image/png' }), {
        onProgress: (value) => progress.push(value),
      });
      const entry = stored.entry;
      expect(entry).toMatchObject({ kind: 'image', mime: 'image/png', source: 'disk', name: 'e2e-api.png' });
      expect(entry.url).toMatch(/^\/cabinet\/entries\/[^/]+\/content$/);
      expect(entry.download_url).toMatch(/^\/cabinet\/entries\/[^/]+\/download$/);
      expect(Object.keys(entry.variants)).toContain('thumb');
      expect(entry.preview).toEqual({ type: 'image', url: entry.url });
      expect(progress).toContain(1);

      const response = await fetch(`${origin}${entry.url}`);
      expect(response.ok).toBe(true);
      expect(new Uint8Array(await response.arrayBuffer())).toEqual(bytes);

      const renamed = await client.updateEntry(entry.id, { name: 'e2e-api-renamed.png' });
      expect(renamed.name).toBe('e2e-api-renamed.png');
      expect((await client.list('contacts/1')).entries.map((item) => item.name)).toContain('e2e-api-renamed.png');

      await client.deleteEntry(entry.id);
      expect((await client.list('contacts/1')).entries.map((item) => item.name)).not.toContain('e2e-api-renamed.png');
    },
    60_000,
  );

  it(
    'shows the file in the browser, previews it, offers the built-in actions, and deletes it through the UI',
    async () => {
      const stored = await client.upload('contacts/1', new File([png()], 'e2e-ui.png', { type: 'image/png' }));
      expect(stored.entry.preview.type).toBe('image');
      const previewUrl = stored.entry.preview.type === 'image' ? stored.entry.preview.url : null;

      const view = rtl.render(
        createElement(contextModule.CabinetProvider, { client }, createElement(browserModule.FileBrowser, { root: 'contacts/1' })),
      );
      const row = await rtl.screen.findByRole('option', { name: /e2e-ui\.png/ }, { timeout: 10_000 });
      expect(view.container.querySelector('.cab-item img')).toBeTruthy();

      rtl.fireEvent.click(row);
      const preview = await rtl.screen.findByAltText('e2e-ui.png');
      expect(preview.getAttribute('src')).toBe(previewUrl);

      rtl.fireEvent.contextMenu(row);
      const menu = await rtl.screen.findByRole('menu');
      for (const name of ['Open', 'Download', 'Rename', 'Move to…', 'Duplicate…', 'Delete']) {
        expect(rtl.within(menu).getByRole('menuitem', { name }), name).toBeTruthy();
      }

      rtl.fireEvent.click(rtl.within(menu).getByRole('menuitem', { name: 'Delete' }));
      const dialog = await rtl.screen.findByRole('dialog', { name: /e2e-ui\.png/ });
      rtl.fireEvent.click(rtl.within(dialog).getByRole('button', { name: 'Delete' }));

      await rtl.waitFor(() => expect(rtl.screen.queryByRole('option', { name: /e2e-ui\.png/ })).toBeNull(), { timeout: 10_000 });
      expect((await client.list('contacts/1')).entries.map((item) => item.name)).not.toContain('e2e-ui.png');
    },
    60_000,
  );
});

function installDom(withDom: JSDOM) {
  const globals = globalThis as unknown as Record<string, unknown>;
  for (const key of domGlobals) {
    const value = (withDom.window as unknown as Record<string, unknown>)[key];
    if (value !== undefined) Object.defineProperty(globals, key, { value, configurable: true, writable: true });
  }
  for (const key of Object.getOwnPropertyNames(withDom.window)) {
    if (!(key in globals)) {
      Object.defineProperty(globals, key, { value: (withDom.window as unknown as Record<string, unknown>)[key], configurable: true, writable: true });
    }
  }
}

function primeCookies(): Promise<void> {
  return new Promise((resolve, reject) => {
    if (!dom) return reject(new Error('the browser is not ready'));
    const request = new dom.window.XMLHttpRequest();
    request.open('GET', `${origin}/cabinet/folders?path=contacts%2F1`);
    request.withCredentials = true;
    request.setRequestHeader('Accept', 'application/json');
    request.onload = () => (request.status === 200 ? resolve() : reject(new Error(`the first request failed with ${request.status}`)));
    request.onerror = () => reject(new Error('the first request failed'));
    request.send();
  });
}

function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const probe = createServer();
    probe.on('error', reject);
    probe.listen(0, '127.0.0.1', () => {
      const address = probe.address();
      if (typeof address !== 'object' || address === null) return reject(new Error('no free port'));
      probe.close(() => resolve(address.port));
    });
  });
}

async function waitForServer() {
  const deadline = Date.now() + 30_000;
  while (Date.now() < deadline) {
    if (server?.exitCode !== null) throw new Error(`the server stopped before it answered:\n${serverLog}`);
    try {
      if ((await fetch(`${origin}/up`)).ok) return;
    } catch {
      // The server is still starting.
    }
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
  throw new Error(`the server did not answer:\n${serverLog}`);
}

async function stopServer() {
  if (!server || server.exitCode !== null) return;
  const stopped = new Promise<void>((resolve) => server?.once('exit', () => resolve()));
  server.kill('SIGTERM');
  await Promise.race([stopped, new Promise<void>((resolve) => setTimeout(resolve, 5000))]);
  if (server.exitCode === null) server.kill('SIGKILL');
}
