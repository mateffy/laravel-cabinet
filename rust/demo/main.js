// The laravel-cabinet demo app (../example), running in the browser with laravel-rust-wasm.
import './fonts.css';
import 'laravel-rust-wasm/ui.css';
import { mountApp } from 'laravel-rust-wasm/ui';

const statusElement = document.getElementById('status');
const consoleToggle = document.getElementById('console-toggle');

const app = mountApp(document.getElementById('app'), {
    // The page is at /demo/, the bundle at /demo/bundle/ (laravel-rust-wasm build --out .../bundle).
    bundle: 'bundle/',
    title: '<span class="lrw-hl">Files demo</span> is loading.',
    intro: 'A small CRM built with laravel-cabinet. Each contact has a folder of its own, with fixed folders for photos, documents, videos, and a logo. Upload files, make folders, paste a YouTube link, and open the thumbnails: the app makes them with Rust, in your browser.',
    footnote:
        'The whole app runs in your browser: its HTTP server, its SQLite database, and the image resizing. <a href="https://github.com/mateffy/laravel-rust-wasm">laravel-rust-wasm</a> compiles it to WebAssembly. Your files stay in your browser; a reload starts again. The app can\'t reach YouTube from the sandbox, so a pasted video gets its ID as its name. Needs a current Chrome, Edge, or Firefox.',
    env: {
        APP_NAME: 'Acme CRM',
        DATABASE_URL: 'sqlite://storage/app/database.sqlite?mode=rwc',
        QUEUE_CONNECTION: 'sync',
        SESSION_DRIVER: 'database',
        CACHE_STORE: 'database',
    },
    setup: [
        { args: ['migrate', '--force'], label: 'Create the database' },
        { args: ['db:seed', '--force'], label: 'Add the demo contacts and files' },
        { args: ['cabinet:variants'], label: 'Make the thumbnails, with Rust' },
    ],
    onStatus(state, text) {
        statusElement.dataset.state = state;
        statusElement.lastElementChild.textContent = state === 'ready' ? 'Running in your browser' : text;
    },
    onConsole(open) {
        consoleToggle.setAttribute('aria-expanded', String(open));
    },
});

consoleToggle.addEventListener('click', () => app.toggleConsole());
