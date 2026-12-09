import { defineConfig } from 'vite';
import laravelRustWasm from 'laravel-rust-wasm/vite';

// On laravel-cabinet.mateffy.org, the page is at /demo/. The plugin serves the service worker and its
// host document at the root of the site, and `vite build` writes them to dist-root/.
export default defineConfig({
    base: '/demo/',
    plugins: [laravelRustWasm()],
    server: { port: 5291 },
    preview: { port: 5291 },
});
