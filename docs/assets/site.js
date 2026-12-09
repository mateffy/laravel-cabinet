// The animations of the site. Each one runs only while it is on screen, and none runs when the
// reader asks for reduced motion: then the page shows the static figures in the HTML.
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)').matches;
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const NS = 'http://www.w3.org/2000/svg';

function el(tag, attrs, parent, text) {
  const node = document.createElementNS(NS, tag);
  for (const [name, value] of Object.entries(attrs)) node.setAttribute(name, String(value));
  if (text !== undefined) node.textContent = text;
  parent?.append(node);
  return node;
}

/** Runs `loop` again and again while `element` is visible. `step(ms)` waits, and stays paused while the element is off screen. */
function whileVisible(element, loop, threshold = 0.25) {
  let visible = false;
  let running = false;
  let wake = null;
  const step = async (ms) => {
    await wait(ms);
    while (!visible) await new Promise((resolve) => (wake = resolve));
  };
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    if (!visible) return;
    wake?.();
    wake = null;
    if (running) return;
    running = true;
    (async () => {
      for (;;) await loop(step);
    })();
  }, { threshold }).observe(element);
}

const ease = (t) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2);

/** Plays an animation of a class again, also when the element has it already. */
function replay(node, className) {
  node.classList.remove(className);
  void node.offsetWidth;
  node.classList.add(className);
}

// ---------------------------------------------------------------------------------------------
// Short inline code stays on one line; long code, such as a path, may wrap.
function shortCode() {
  for (const code of document.querySelectorAll(':not(pre) > code')) {
    if (code.textContent.length <= 24) code.classList.add('short');
  }
}

// Blocks fade in as they scroll into view. Siblings in a group come in one after the other.
function reveal() {
  for (const group of document.querySelectorAll('[data-stagger]')) {
    [...group.querySelectorAll('.reveal')].forEach((item, i) => item.style.setProperty('--delay', `${(i % 4) * 0.07}s`));
  }
  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      entry.target.classList.add('in');
      observer.unobserve(entry.target);
    }
  }, { rootMargin: '0px 0px -8% 0px' });
  document.querySelectorAll('.reveal').forEach((item) => observer.observe(item));
}

// ---------------------------------------------------------------------------------------------
// The hero: a file browser on the folder of contact 42. A photo comes in and gets its thumbnail,
// a user makes a folder, a PDF is refused, and a YouTube link becomes a video.
const LOCK = '<span class="lock"><svg viewBox="0 0 12 12" aria-hidden="true"><rect x="2" y="5.5" width="8" height="6" fill="#fff"/><path d="M4 5.5V4a2 2 0 0 1 4 0v1.5" fill="none" stroke="#fff" stroke-width="1.6"/></svg></span>';
const LANDSCAPE = '<svg class="photo" viewBox="0 0 80 60" preserveAspectRatio="xMidYMid slice" aria-hidden="true"><rect width="80" height="60" fill="#7fd1ff"/><circle cx="60" cy="16" r="8" fill="#ffde59" stroke="#000" stroke-width="2"/><path d="M0 44 L22 26 L38 40 L52 30 L80 48 V60 H0 Z" fill="#8ff0a4" stroke="#000" stroke-width="2"/></svg>';
const STOREFRONT = '<svg class="photo" viewBox="0 0 80 60" preserveAspectRatio="xMidYMid slice" aria-hidden="true"><rect width="80" height="60" fill="#ff8fc8"/><rect x="14" y="18" width="52" height="42" fill="#fff8e7" stroke="#000" stroke-width="2"/><rect x="24" y="30" width="12" height="12" fill="#7fd1ff" stroke="#000" stroke-width="2"/><rect x="44" y="30" width="12" height="30" fill="#b8a6ff" stroke="#000" stroke-width="2"/></svg>';

const tiles = {
  fixed: (label, meta) => `<div class="tile" data-name="${label}"><div class="tile-art"><i class="ico-folder"></i>${LOCK}</div><b>${label}</b><small>${meta}</small></div>`,
  dynamic: (label) => `<div class="tile dynamic" data-name="${label}"><div class="tile-art"><i class="ico-folder"></i></div><b>${label}</b><small>folder</small></div>`,
  editing: () => '<div class="tile dynamic"><div class="tile-art"><i class="ico-folder"></i></div><span class="name-edit" data-edit></span><small>new folder</small></div>',
  photo: (name, art, meta) => `<div class="tile" data-name="${name}"><div class="tile-art">${art}</div><b>${name}</b><small>${meta}</small></div>`,
  uploading: (name) => `<div class="tile" data-name="${name}"><div class="tile-art"><span class="ext">JPG</span><span class="meter"><i></i></span></div><b>${name}</b><small>uploading</small></div>`,
  resolving: () => '<div class="tile"><div class="tile-art video"><span class="spin" style="border-color:#fff;border-top-color:transparent"></span></div><b>youtu.be/Acme-Tour01</b><small>asking YouTube</small></div>',
  video: () => '<div class="tile"><div class="tile-art video thumb-in"><span class="scene"></span><span class="src-tag">youtube</span><span class="play"></span></div><b>Acme factory tour</b><small>video · youtube</small></div>',
  empty: (text) => `<div class="fb-empty">${text}</div>`,
};

function hero() {
  const root = document.querySelector('[data-hero]');
  if (!root || reducedMotion) return;
  const $ = (selector) => root.querySelector(selector);
  const crumbs = $('[data-crumbs]');
  const rules = $('[data-rules]');
  const grid = $('[data-grid]');
  const body = $('[data-body]');
  const toast = $('[data-toast]');
  const toastText = $('[data-toast-text]');
  const drag = $('[data-drag]');
  const dragText = $('[data-drag-text]');
  const cursor = $('[data-cursor]');
  const input = $('[data-input]');
  const inputText = $('[data-input-text]');
  const log = document.querySelector('[data-log]');
  const button = (name) => $(`[data-btn="${name}"]`);

  function setCrumbs(names) {
    crumbs.innerHTML = names.map((name) => `<span class="crumb">${name}</span>`).join('<span class="sep">/</span>');
    crumbs.lastElementChild.classList.add('in');
  }
  function setRules(text) {
    rules.textContent = text;
    replay(rules, 'in');
  }
  function setGrid(html) {
    grid.innerHTML = html.join('');
    grid.querySelectorAll('.tile').forEach((tile, i) => {
      tile.style.animationDelay = `${i * 0.05}s`;
      tile.classList.add('in');
    });
  }
  function addTile(html, first = false) {
    grid.querySelector('.fb-empty')?.remove();
    const holder = document.createElement('div');
    holder.innerHTML = html;
    const tile = holder.firstElementChild;
    tile.classList.add('in');
    if (first) grid.prepend(tile);
    else grid.append(tile);
    return tile;
  }
  function pushLog(method, path, status) {
    const row = document.createElement('li');
    row.className = 'in';
    row.innerHTML = `<span class="m">${method}</span><span class="p">${path}</span><span class="s${status >= 400 ? ' err' : ''}">${status}</span>`;
    log.append(row);
    while (log.children.length > 3) log.firstElementChild.remove();
  }

  // The cursor's tip is the top left corner of its box.
  const at = (target) => {
    const box = root.getBoundingClientRect();
    const rect = target.getBoundingClientRect();
    return [rect.left - box.left + rect.width / 2, rect.top - box.top + rect.height / 2];
  };
  const place = (node, [x, y], ms) => {
    node.style.transition = ms ? `transform ${ms}ms cubic-bezier(.5, 0, .2, 1), opacity .25s` : 'opacity .25s';
    node.style.transform = `translate(${x}px, ${y}px)`;
  };

  const showRoot = (photos = 2) => {
    setCrumbs(['contacts', 'Globex']);
    setRules('model folder · 4 fixed');
    setGrid([
      tiles.fixed('Photos', `image · ${photos}`),
      tiles.fixed('Documents', 'pdf, document · 3'),
      tiles.fixed('Videos', 'video · 0'),
      tiles.fixed('Logo', 'image · one'),
    ]);
  };

  let first = true;
  whileVisible(root, async (step) => {
    const width = root.clientWidth;
    const move = async (target, ms = 750, withDrag = false) => {
      const point = Array.isArray(target) ? target : at(target);
      place(cursor, point, ms);
      if (withDrag) place(drag, [point[0] + 12, point[1] + 14], ms);
      await step(ms);
    };
    const click = async (node) => {
      replay(cursor, 'click');
      node?.classList.add(node.classList.contains('fb-btn') ? 'press' : 'hot');
      await step(260);
      node?.classList.remove('press');
    };
    const dropFile = async (name, pdf) => {
      dragText.textContent = name;
      drag.classList.toggle('pdf', pdf);
      const start = [width - 34, at(body)[1] - 60];
      place(cursor, start, 0);
      place(drag, [start[0] + 12, start[1] + 14], 0);
      await step(60);
      drag.classList.add('on');
      await step(300);
      await move([width * 0.45, at(grid)[1] + 10], 950, true);
      body.classList.add('drop');
      await step(450);
      body.classList.remove('drop');
      drag.classList.remove('on');
    };

    // The folder of the contact, with its fixed folders.
    showRoot();
    log.innerHTML = '';
    pushLog('GET', '/folders?path=contacts/42', 200);
    place(cursor, [width * 0.7, 250], 0);
    cursor.classList.add('on');
    await step(first ? 900 : 1200);
    first = false;

    const photos = grid.querySelector('[data-name="Photos"]');
    await move(photos.querySelector('.tile-art'));
    await click(photos);
    setCrumbs(['contacts', 'Globex', 'Photos']);
    setRules('image · thumb, large');
    setGrid([tiles.photo('front-desk.jpg', LANDSCAPE, 'image · 1.2 MB')]);
    pushLog('GET', '/folders?path=contacts/42/photos', 200);
    await step(1100);

    // A photo comes in. The thumbnail is made on the first request for it.
    await dropFile('storefront.jpg', false);
    const upload = addTile(tiles.uploading('storefront.jpg'));
    const art = upload.querySelector('.tile-art');
    await step(40);
    art.querySelector('.meter i').style.width = '100%';
    await step(950);
    pushLog('POST', '/entries · storefront.jpg', 201);
    art.className = 'tile-art making';
    art.innerHTML = '<span class="ext">making thumb…</span>';
    upload.querySelector('small').textContent = 'image · 2.4 MB';
    await step(1300);
    pushLog('GET', '/entries/01JF…/variants/thumb', 200);
    art.className = 'tile-art thumb-in';
    art.innerHTML = STOREFRONT;
    await step(1400);

    // A user makes a folder inside the fixed folder.
    await move(button('folder'));
    await click(button('folder'));
    const folder = addTile(tiles.editing(), true);
    const edit = folder.querySelector('[data-edit]');
    await step(350);
    for (const char of 'Site visit') {
      edit.textContent += char;
      await step(85);
    }
    await step(450);
    edit.outerHTML = '<b>Site visit</b>';
    folder.querySelector('small').textContent = 'folder';
    pushLog('POST', '/folders · Site visit', 201);
    await step(1400);

    // A PDF doesn't fit the rules of Photos.
    await dropFile('invoice.pdf', true);
    replay(body, 'reject');
    toastText.textContent = 'this folder accepts image, not pdf';
    toast.classList.add('on');
    pushLog('POST', '/entries · invoice.pdf', 422);
    await step(2600);
    toast.classList.remove('on');
    body.classList.remove('reject');
    await step(500);

    // Back to the contact, into Videos, and a YouTube link from the clipboard.
    await move(crumbs.children[2]);
    await click();
    showRoot(3);
    pushLog('GET', '/folders?path=contacts/42', 200);
    await step(900);
    const videos = grid.querySelector('[data-name="Videos"]');
    await move(videos.querySelector('.tile-art'));
    await click(videos);
    setCrumbs(['contacts', 'Globex', 'Videos']);
    setRules('video · disk, youtube, vimeo');
    setGrid([tiles.empty('Drop files here, or paste a link')]);
    pushLog('GET', '/folders?path=contacts/42/videos', 200);
    await step(1000);
    inputText.textContent = '';
    input.classList.add('on');
    await step(600);
    inputText.textContent = 'https://youtu.be/Acme-Tour01';
    await step(900);
    input.classList.remove('on');
    const video = addTile(tiles.resolving());
    await step(1000);
    pushLog('POST', '/links · youtu.be/Acme-Tour01', 201);
    video.outerHTML = tiles.video();
    await step(2800);
    cursor.classList.remove('on');
    await step(400);
  }, 0.3);
}

// ---------------------------------------------------------------------------------------------
// The feature cards: a small live figure in each.
function features() {
  if (reducedMotion) return;
  const viz = (name) => document.querySelector(`[data-viz="${name}"]`);

  // A model's key gives its folder's path, and the fixed folders appear inside it.
  const paths = viz('paths');
  if (paths) {
    const id = paths.querySelector('[data-id]');
    const path = paths.querySelector('[data-path]');
    const rows = paths.querySelector('.counter b');
    const keys = ['42', '7', '1138'];
    const fixed = ['photos', 'documents', 'videos', 'logo'];
    let turn = 0;
    whileVisible(paths, async (step) => {
      const key = keys[turn % keys.length];
      id.textContent = '';
      id.classList.add('caret');
      path.innerHTML = 'contacts/';
      for (const char of key) {
        id.textContent += char;
        await step(140);
      }
      id.classList.remove('caret');
      await step(250);
      path.innerHTML = `contacts/<b class="seg in">${key}</b>`;
      await step(500);
      rows.textContent = '0';
      for (const [index, name] of fixed.slice(0, 2 + (turn % 3)).entries()) {
        path.innerHTML = `contacts/<b>${key}</b>/<span class="seg in">${name}</span>`;
        rows.textContent = String(index + 1);
        replay(rows, 'in');
        await step(800);
      }
      turn++;
      await step(900);
    }, 0.4);
  }

  // Rows come in one by one: added, or refused with the reason.
  for (const name of ['rules', 'auth']) {
    const box = viz(name);
    if (!box) continue;
    const rows = [...box.querySelectorAll('.rows > div')];
    rows.forEach((row) => row.classList.remove('on'));
    whileVisible(box, async (step) => {
      rows.forEach((row) => row.classList.remove('on'));
      await step(500);
      for (const row of rows) {
        row.classList.add('on');
        await step(1000);
      }
      await step(2400);
    }, 0.4);
  }

  // One enum, one URL each. A name that isn't in the enum is a 404.
  const variants = viz('variants');
  if (variants) {
    const code = variants.querySelector('.viz-code');
    const frame = variants.querySelector('[data-frame]');
    const picture = frame.querySelector('i');
    const spec = variants.querySelector('[data-spec]');
    const url = variants.querySelector('[data-url]');
    const status = variants.querySelector('[data-status]');
    const states = [
      { code: 'entry.<span class="f">url</span>(Variant::<span class="n">Thumb</span>)', spec: 'cover(320, 320) · webp', url: '/cabinet/entries/01JF…/variants/thumb', status: '200', size: [56, 56] },
      { code: 'entry.<span class="f">url</span>(Variant::<span class="n">Large</span>)', spec: 'contain(1280, 1280) · webp', url: '/cabinet/entries/01JF…/variants/large', status: '200', size: [100, 66] },
      { code: '<span class="f">GET</span> …/variants/<span class="n">huge</span>', spec: 'not in the enum', url: 'no variant `huge`', status: '404', size: null },
    ];
    let index = 0;
    whileVisible(variants, async (step) => {
      const state = states[index++ % states.length];
      code.innerHTML = state.code;
      spec.textContent = state.spec;
      url.textContent = state.url;
      status.textContent = state.status;
      status.className = `status ${state.size ? 'yes' : 'no'}`;
      replay(status, 'in');
      frame.classList.toggle('missing', !state.size);
      picture.style.width = `${(state.size ?? [40])[0]}px`;
      picture.style.height = `${(state.size ?? [40, 40])[1]}px`;
      await step(2200);
    }, 0.4);
  }

  // Three adapters for the same variant.
  const transformers = viz('transformers');
  if (transformers) {
    const tabs = [...transformers.querySelectorAll('.tabs span')];
    const out = transformers.querySelector('[data-out]');
    const stores = transformers.querySelector('[data-stores]');
    const states = [
      { url: '/cabinet/entries/01JF…/variants/<span class="hl">thumb</span>', stores: 'cabinet/01JF…/thumb.webp', color: 'var(--green)' },
      { url: 'https://img.acme.test/Kc7Q…/rs:<span class="hl">fill:320:320</span>/aHR0cHM6Ly9h…<span class="hl">.webp</span>', stores: 'nothing', color: 'var(--white)' },
      { url: 'https://acme.test/cdn-cgi/image/<span class="hl">width=320,height=320,fit=cover,format=webp</span>/…', stores: 'nothing', color: 'var(--white)' },
    ];
    let index = 0;
    whileVisible(transformers, async (step) => {
      const i = index++ % states.length;
      tabs.forEach((tab, t) => tab.classList.toggle('on', t === i));
      out.innerHTML = states[i].url;
      replay(out, 'in');
      stores.textContent = states[i].stores;
      stores.style.background = states[i].color;
      await step(2400);
    }, 0.4);
  }

  // A pasted URL: which source takes it, and of which kind it is.
  const sources = viz('sources');
  if (sources) {
    const typed = sources.querySelector('[data-typed]');
    const verdict = sources.querySelector('[data-verdict]');
    const history = sources.querySelector('[data-history]');
    const items = [
      ['https://youtu.be/Acme-Tour01', '<b class="yes">youtube</b><b class="meh">video</b><b>ID Acme-Tour01</b>', 'youtube · video'],
      ['spotify:track:0AcmeGlobexVandelay012', '<b class="yes">link</b><b class="meh">audio</b><b>stored, not fetched</b>', 'link · audio'],
      ['https://vimeo.com/123456789', '<b class="yes">vimeo</b><b class="meh">video</b><b>ID 123456789</b>', 'vimeo · video'],
      ['javascript:alert(1)', '<b class="no">422</b><b>no source recognizes it</b>', 'refused'],
      ['https://globex.example/brochure', '<b class="yes">link</b><b class="meh">link</b><b>stored, not fetched</b>', 'link · link'],
    ];
    let index = 0;
    const done = [];
    whileVisible(sources, async (step) => {
      const [url, result, short] = items[index++ % items.length];
      verdict.innerHTML = '';
      typed.textContent = '';
      typed.classList.add('caret');
      for (const char of url) {
        typed.textContent += char;
        await step(32);
      }
      typed.classList.remove('caret');
      await step(350);
      verdict.innerHTML = result;
      replay(verdict, 'in');
      done.unshift(`${url.length > 30 ? `${url.slice(0, 29)}…` : url} → ${short}`);
      done.length = Math.min(done.length, 2);
      await step(1900);
      history.innerHTML = done.map((line) => `<div>${line}</div>`).join('');
    }, 0.4);
  }

  // One stored file in two folders. It goes with its last entry.
  const share = viz('share');
  if (share) {
    const places = share.querySelector('[data-places]');
    const file = share.querySelector('[data-file]');
    const count = share.querySelector('[data-count]');
    const note = share.querySelector('[data-share-note]');
    const state = share.querySelector('[data-share-state]');
    const set = (entries, text, label, color) => {
      count.textContent = `${entries} ${entries === 1 ? 'entry' : 'entries'}`;
      note.textContent = text;
      state.textContent = label;
      state.style.background = color;
    };
    whileVisible(share, async (step) => {
      places.innerHTML = '<div class="in">contacts/42/photos</div>';
      file.classList.remove('gone');
      set(1, 'add_upload() · disk: 1 file', 'kept', 'var(--green)');
      await step(1600);
      places.insertAdjacentHTML('beforeend', '<div class="in">shared/brand</div>');
      set(2, 'copy_to("shared/brand")', 'same file', 'var(--yellow)');
      await step(1900);
      places.children[0].classList.add('out');
      set(1, 'delete() · 1 entry left', 'kept', 'var(--green)');
      await step(1900);
      places.children[1].classList.add('out');
      file.classList.add('gone');
      set(0, 'delete() · the last entry', 'deleted', 'var(--red)');
      await step(2400);
    }, 0.4);
  }

  // Each tenant's files in its own directory, its rows in its own database.
  const tenants = viz('tenants');
  if (tenants) {
    const acme = tenants.querySelector('[data-tenant="acme"]');
    const globex = tenants.querySelector('[data-tenant="globex"]');
    const lines = [
      [acme, 'tenants/acme/cabinet/01JF…/logo.png'],
      [acme, 'cabinet_entries · 1 row'],
      [globex, 'tenants/globex/cabinet/01JG…/logo.png'],
      [globex, 'cabinet_entries · 1 row'],
      [acme, 'tenants/acme/cabinet/01JH…/offer.pdf'],
    ];
    whileVisible(tenants, async (step) => {
      acme.innerHTML = '';
      globex.innerHTML = '';
      await step(500);
      for (const [list, text] of lines) {
        list.insertAdjacentHTML('beforeend', `<li class="in">${text}</li>`);
        await step(850);
      }
      await step(900);
      globex.innerHTML = '<li class="in" style="background:var(--red)">tenant deleted, files too</li>';
      await step(2400);
    }, 0.4);
  }
}

// ---------------------------------------------------------------------------------------------
// The docs menu: marks the section on screen, and shows how far you have read the docs.
function docsMenu() {
  const menu = document.querySelector('[data-toc]');
  const docs = document.querySelector('#docs .doc-body');
  if (!menu || !docs) return;
  const links = [...menu.querySelectorAll('nav a')];
  const sections = links.map((link) => document.querySelector(link.hash));
  const meter = menu.querySelector('[data-toc-meter]');
  const pct = menu.querySelector('[data-toc-pct]');
  let current = -1;
  let queued = false;

  const update = () => {
    queued = false;
    const line = innerHeight * 0.3;
    let index = 0;
    sections.forEach((section, i) => {
      if (section.getBoundingClientRect().top <= line) index = i;
    });
    const box = docs.getBoundingClientRect();
    const read = Math.min(1, Math.max(0, (line - box.top) / (box.height - innerHeight * 0.5)));
    meter.style.width = `${read * 100}%`;
    pct.textContent = `${Math.round(read * 100)} %`;
    if (index === current) return;
    current = index;
    links.forEach((link, i) => link.classList.toggle('on', i === index));
    // In the row of the narrow layout, keep the current link in view.
    const row = links[index].parentElement;
    if (row.scrollWidth > row.clientWidth) {
      row.scrollTo({ left: links[index].offsetLeft - 16, behavior: reducedMotion ? 'auto' : 'smooth' });
    }
  };
  addEventListener('scroll', () => {
    if (!queued) requestAnimationFrame(update);
    queued = true;
  }, { passive: true });
  addEventListener('resize', update);
  update();
}

// ---------------------------------------------------------------------------------------------
// "How it works": an isometric scene. The page with the file browser, your app with cabinet, the
// database, the disk, and YouTube pass four requests along.
const S = 44;
const COS = Math.cos(Math.PI / 6);
const project = (x, y, z = 0) => [(x - y) * COS * S, (x + y) * 0.5 * S - z * S];
const pts = (points) => points.map(([x, y, z]) => project(x, y, z).join(',')).join(' ');

/** A group whose local x/y in pixels lie on a face of the grid: 'left' is a face y = const, 'right' a face x = const, 'top' a face z = const. */
function face(parent, kind, [x, y, z]) {
  const [ox, oy] = project(x, y, z);
  const matrix = { left: [COS, 0.5, 0, 1], right: [COS, -0.5, 0, 1], top: [COS, 0.5, -COS, 0.5] }[kind];
  return el('g', { transform: `matrix(${matrix.join(' ')} ${ox} ${oy})` }, parent);
}

function box(parent, [x0, y0, z0], [x1, y1, z1], colors, className = '') {
  const group = el('g', { class: `iso-box ${className}` }, parent);
  el('polygon', { points: pts([[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]]), fill: colors.left }, group);
  el('polygon', { points: pts([[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]]), fill: colors.right }, group);
  el('polygon', { points: pts([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]]), fill: colors.top }, group);
  return group;
}

function cylinder(parent, [cx, cy], radius, z0, z1, colors) {
  const group = el('g', { class: 'iso-box' }, parent);
  const rx = radius * S * COS * Math.SQRT2;
  const ry = radius * S * 0.5 * Math.SQRT2;
  const [x, yBottom] = project(cx, cy, z0);
  const [, yTop] = project(cx, cy, z1);
  el('path', { d: `M ${x - rx} ${yTop} L ${x - rx} ${yBottom} A ${rx} ${ry} 0 0 0 ${x + rx} ${yBottom} L ${x + rx} ${yTop} Z`, fill: colors.left }, group);
  el('ellipse', { cx: x, cy: yTop, rx, ry, fill: colors.top }, group);
  return group;
}

function sticker(parent, [x, y], text, fill = '#fff') {
  const group = el('g', { class: 'iso-sticker', transform: `translate(${x} ${y})` }, parent);
  const width = text.length * 8.2 + 22;
  el('rect', { x: -width / 2 + 4, y: -12, width, height: 26, fill: '#000' }, group);
  el('rect', { x: -width / 2, y: -16, width, height: 26, fill }, group);
  el('text', { x: 0, y: 2, 'text-anchor': 'middle' }, group, text);
  return group;
}

function routeLength(route) {
  let length = 0;
  for (let i = 1; i < route.length; i++) length += Math.hypot(route[i][0] - route[i - 1][0], route[i][1] - route[i - 1][1]);
  return length;
}

function pointOn(route, t) {
  let left = routeLength(route) * t;
  for (let i = 1; i < route.length; i++) {
    const [a, b] = [route[i - 1], route[i]];
    const segment = Math.hypot(b[0] - a[0], b[1] - a[1]);
    if (left <= segment || i === route.length - 1) {
      const f = segment === 0 ? 1 : Math.min(left / segment, 1);
      return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f];
    }
    left -= segment;
  }
  return route[route.length - 1];
}

class Jump extends Error {}

// Time to read the caption and the code, the trip of a message, and time to see what changed.
const READ = 1100;
const TRAVEL = 1100;
const SEE = 850;
const BETWEEN_STEPS = 700;

const VIOLET = { top: '#ddd4ff', left: '#8f78ef', right: '#b8a6ff' };
const BLUE = { top: '#c9edff', left: '#4fb3e8', right: '#7fd1ff' };
const GREEN = { top: '#c7f8d2', left: '#5fd17b', right: '#8ff0a4' };
const YELLOW = { top: '#fff0a6', left: '#e6bd2e', right: '#ffde59' };
const BLACK = { top: '#333', left: '#000', right: '#111' };

function flow() {
  const root = document.querySelector('[data-flow]');
  if (!root) return;
  const svg = root.querySelector('svg');
  const caption = root.querySelector('[data-flow-caption]');
  const badge = root.querySelector('[data-flow-badge]');
  const pauseButton = root.querySelector('[data-flow-pause]');
  const stepButtons = [...root.querySelectorAll('[data-flow-step]')];
  const scroller = root.querySelector('.flow-scroll');

  // Ground: the browser at the left, your server in the middle, YouTube in a corner.
  const scene = el('g', {}, svg);
  box(scene, [-0.6, -0.6, -0.5], [10.6, 10.6, 0], { top: '#fffdf6', left: '#f0dca0', right: '#e3c97f' });
  const ground = face(scene, 'top', [-0.6, -0.6, 0]);
  for (let i = 1; i < 11.2; i++) {
    el('line', { x1: i * S, y1: 0, x2: i * S, y2: 11.2 * S, class: 'iso-grid' }, ground);
    el('line', { x1: 0, y1: i * S, x2: 11.2 * S, y2: i * S, class: 'iso-grid' }, ground);
  }
  const rect = (x0, y0, x1, y1, attrs) =>
    el('rect', { x: (x0 + 0.6) * S, y: (y0 + 0.6) * S, width: (x1 - x0) * S, height: (y1 - y0) * S, ...attrs }, ground);
  const groundText = (x, y, text) => el('text', { x: (x + 0.6) * S, y: (y + 0.6) * S, class: 'iso-ground-text' }, ground, text);
  rect(0.2, 4.6, 3.1, 10.2, { fill: '#7fd1ff26' });
  rect(3.3, 3.0, 10.4, 10.2, { fill: '#b8a6ff1f', class: 'iso-zone' });
  rect(8.1, 0.1, 10.4, 2.7, { fill: '#8ff0a440' });
  groundText(0.35, 9.95, 'BROWSER');
  groundText(3.5, 9.95, "YOUR APP'S SERVER");

  // Wires. Each ends in front of a face that you can see, so a message never passes behind a block.
  const z = 0.02;
  const routes = {
    pageApp: [[2.45, 7.0, z], [4.6, 7.0, z], [4.6, 6.1, z]],
    appDb: [[5.5, 6.1, z], [5.5, 8.8, z], [5.9, 8.8, z]],
    appDisk: [[6.1, 5.6, z], [7.2, 5.6, z], [7.2, 6.2, z], [9.0, 6.2, z], [9.0, 5.9, z]],
    appYt: [[6.1, 4.2, z], [7.2, 4.2, z], [7.2, 2.3, z], [9.3, 2.3, z], [9.3, 2.0, z]],
  };
  const wires = {};
  for (const [name, route] of Object.entries(routes)) {
    el('polyline', { points: pts(route), class: 'iso-track' }, scene);
    wires[name] = el('polyline', { points: pts(route), class: 'iso-wire' }, scene);
  }

  const actors = {};
  const group = (actor) => (actors[actor] = el('g', { class: 'iso-actor', 'data-actor': actor }, scene));

  // YouTube: asked about a pasted link, with oEmbed.
  const yt = group('yt');
  box(yt, [8.6, 0.5, 0], [10.0, 1.9, 1.3], GREEN);
  const ytSide = face(yt, 'left', [8.6, 1.9, 1.3]);
  el('rect', { x: 18, y: 14, width: 26, height: 19, fill: '#ff6b6b', stroke: '#000', 'stroke-width': 2 }, ytSide);
  el('polygon', { points: '27,18 27,29 37,23.5', fill: '#000' }, ytSide);
  el('text', { x: 8, y: 48, class: 'iso-face-small' }, ytSide, 'oEmbed');
  const [ytX, ytY] = project(9.3, 1.2, 1.3);
  sticker(yt, [ytX, ytY - 34], 'youtube.com', '#8ff0a4');

  // The page: a monitor. Its screen shows the file browser.
  const page = group('page');
  box(page, [1.5, 7.3, 0], [2.4, 8.2, 0.12], BLACK);
  box(page, [1.8, 7.6, 0.12], [2.1, 7.9, 0.55], BLACK);
  box(page, [1.75, 5.55, 0.55], [2.15, 9.95, 3.05], BLACK);
  const W = 4.1 * S;
  const H = 2.2 * S;
  const screen = face(page, 'right', [2.15, 9.85, 2.9]);
  el('rect', { x: 0, y: 0, width: W, height: H, fill: '#fff' }, screen);
  el('rect', { x: 0, y: 0, width: W, height: 15, fill: '#b8a6ff' }, screen);
  el('text', { x: 6, y: 11, class: 'iso-screen-url' }, screen, 'acme-crm.test/contacts/42');
  const crumb = el('text', { x: 7, y: 29, class: 'iso-screen-crumb' }, screen, '');
  const screenTiles = el('g', {}, screen);

  // Your app: the Laravel Rust binary, with cabinet. Lights blink while it works.
  const app = group('app');
  box(app, [3.6, 3.6, 0], [6.0, 6.0, 2.8], VIOLET);
  const rack = face(app, 'left', [3.6, 6.0, 2.8]);
  const leds = [];
  for (let i = 0; i < 4; i++) {
    el('rect', { x: 10, y: 16 + i * 26, width: 2.4 * S - 20, height: 14, class: 'iso-slot' }, rack);
    leds.push(el('circle', { cx: 2.4 * S - 22, cy: 23 + i * 26, r: 3, class: 'iso-led on' }, rack));
    leds.push(el('circle', { cx: 2.4 * S - 32, cy: 23 + i * 26, r: 3, class: 'iso-led on' }, rack));
  }
  const appSide = face(app, 'right', [6.0, 6.0, 2.8]);
  el('text', { x: 10, y: 30, class: 'iso-face-text' }, appSide, 'cabinet');
  const appStatus = el('text', { x: 10, y: 48, class: 'iso-face-small' }, appSide, 'ready');
  const [appX, appY] = project(4.8, 4.8, 2.8);
  sticker(app, [appX, appY - 38], 'your app', '#b8a6ff');

  // The disk: the stored files, newest at the top.
  const disk = group('disk');
  box(disk, [7.8, 4.0, 0], [10.2, 5.8, 1.6], BLUE);
  const diskFront = face(disk, 'left', [7.8, 5.8, 1.6]);
  const fileRows = [];
  for (let i = 0; i < 3; i++) {
    const row = el('g', { class: 'iso-file-row' }, diskFront);
    el('rect', { x: 8, y: 8 + i * 20, width: 2.4 * S - 16, height: 15, fill: '#fff', stroke: '#000', 'stroke-width': 2 }, row);
    fileRows.push(el('text', { x: 13, y: 19 + i * 20, class: 'iso-file' }, row, ''));
  }
  const diskSide = face(disk, 'right', [10.2, 5.8, 1.6]);
  el('text', { x: 10, y: 28, class: 'iso-face-text' }, diskSide, 'disk');
  el('text', { x: 10, y: 45, class: 'iso-face-small' }, diskSide, 'cabinet/');
  const [diskX, diskY] = project(9.0, 4.9, 1.6);
  let diskLabel = null;

  // The database: cabinet's three tables.
  const db = group('db');
  for (const [z0, z1] of [[0, 0.5], [0.55, 1.05], [1.1, 1.6]]) cylinder(db, [6.8, 8.8], 0.9, z0, z1, YELLOW);
  const [dbX, dbY] = project(6.8, 8.8, 0);
  const [dbTopX, dbTopY] = project(6.8, 8.8, 1.6);
  let dbLabel = null;

  const overlay = el('g', {}, svg);
  const anchors = {
    yt: [ytX, ytY - 10],
    page: project(1.95, 7.75, 3.05),
    app: [appX, appY - 10],
    disk: [diskX, diskY - 10],
    db: [dbTopX, dbTopY - 24],
  };
  const tints = { yt: '#8ff0a4', page: '#ffde59', app: '#b8a6ff', disk: '#7fd1ff', db: '#ffde59' };

  function spotlight(focus) {
    for (const [name, node] of Object.entries(actors)) node.classList.toggle('dim', !focus.includes(name));
  }

  let bubbleNode = null;
  function bubble(actor, who, code) {
    bubbleNode?.remove();
    const [x, y] = anchors[actor];
    const width = Math.max(code.length * 8.5, who.length * 7) + 28;
    const node = el('g', { class: 'iso-bubble', transform: `translate(${x} ${y})` }, overlay);
    const left = Math.min(Math.max(-width / 2, -430 - x), 430 - x - width);
    el('rect', { x: left + 5, y: -71, width, height: 56, fill: '#000' }, node);
    el('rect', { x: left, y: -76, width, height: 56, fill: '#fff', stroke: '#000', 'stroke-width': 3 }, node);
    el('rect', { x: left + 1.5, y: -74.5, width: width - 3, height: 20, fill: tints[actor] }, node);
    el('polygon', { points: '-9,-21.5 9,-21.5 0,-4', fill: '#fff', stroke: '#000', 'stroke-width': 3, 'stroke-linejoin': 'round' }, node);
    el('rect', { x: -7, y: -24, width: 14, height: 5, fill: '#fff' }, node);
    el('text', { x: left + 12, y: -60, class: 'iso-bubble-who' }, node, who);
    el('text', { x: left + 12, y: -33, class: 'iso-bubble-code' }, node, code);
    bubbleNode = node;
  }

  let files = [];
  function setDisk(list, animate = true) {
    files = list;
    const newest = [...list].reverse().slice(0, 3);
    fileRows.forEach((text, i) => {
      text.textContent = newest[i] ?? '';
      text.parentNode.style.opacity = newest[i] ? 1 : 0.25;
    });
    diskLabel?.remove();
    diskLabel = sticker(disk, [diskX, diskY - 34], `disk · ${list.length} files`, '#7fd1ff');
    if (animate) diskLabel.classList.add('bump');
  }
  function setDb(rows, animate = true) {
    dbLabel?.remove();
    dbLabel = sticker(db, [dbX, dbY + 46], `cabinet_entries · ${rows} ${rows === 1 ? 'row' : 'rows'}`, '#ffde59');
    if (animate) dbLabel.classList.add('bump');
  }
  function setApp(busy, text) {
    leds.forEach((led) => led.classList.toggle('blink', busy));
    appStatus.textContent = text;
  }

  // The screen: a breadcrumb and a row of tiles.
  const TILE = 30;
  function drawTile(index, kind, label) {
    const x = 7 + index * (TILE + 5);
    const y = 36;
    const tile = el('g', { transform: `translate(${x} ${y})` }, screenTiles);
    const fill = { thumb: '#7fd1ff', video: '#1d1b24', progress: '#fff', file: '#fff8e7' }[kind] ?? '#fff8e7';
    el('rect', { x: 0, y: 0, width: TILE, height: 24, fill, stroke: '#000', 'stroke-width': 1.5 }, tile);
    if (kind === 'fixed' || kind === 'dynamic') {
      el('rect', { x: 8, y: 9, width: 14, height: 10, fill: kind === 'fixed' ? '#ffde59' : '#ff8fc8', stroke: '#000', 'stroke-width': 1.2 }, tile);
      el('rect', { x: 8, y: 7, width: 6, height: 3, fill: kind === 'fixed' ? '#ffde59' : '#ff8fc8', stroke: '#000', 'stroke-width': 1.2 }, tile);
      if (kind === 'fixed') el('rect', { x: 22, y: 2, width: 6, height: 6, fill: '#000' }, tile);
    } else if (kind === 'thumb') {
      el('circle', { cx: 22, cy: 7, r: 3, fill: '#ffde59', stroke: '#000', 'stroke-width': 1 }, tile);
      el('path', { d: 'M0.75 19 L9 11 L15 17 L20 13 L29.25 19 V23.25 H0.75 Z', fill: '#8ff0a4', stroke: '#000', 'stroke-width': 1 }, tile);
    } else if (kind === 'video') {
      el('rect', { x: 10, y: 7, width: 10, height: 9, fill: '#ff8fc8', stroke: '#000', 'stroke-width': 1 }, tile);
      el('polygon', { points: '13.5,9 13.5,14 17.5,11.5', fill: '#000' }, tile);
    } else if (kind === 'progress') {
      el('rect', { x: 4, y: 16, width: 22, height: 4, fill: '#fff', stroke: '#000', 'stroke-width': 1 }, tile);
      el('rect', { x: 4, y: 16, width: 13, height: 4, fill: '#b8a6ff' }, tile);
    } else if (kind === 'file') {
      el('text', { x: 15, y: 15, 'text-anchor': 'middle', class: 'iso-screen-label' }, tile, 'JPG');
    }
    el('text', { x: 0, y: 34, class: 'iso-screen-label' }, tile, label);
  }
  function setScreen(path, list, empty = 'paste a link') {
    crumb.textContent = path;
    screenTiles.replaceChildren();
    if (!list.length) {
      el('rect', { x: 7, y: 36, width: W - 14, height: 34, fill: 'none', stroke: '#0000004d', 'stroke-width': 1.5, 'stroke-dasharray': '4 3' }, screenTiles);
      el('text', { x: W / 2, y: 56, 'text-anchor': 'middle', class: 'iso-screen-label' }, screenTiles, empty);
    }
    list.forEach(([kind, label], i) => drawTile(i, kind, label));
  }

  const PHOTOS = 'contacts / Globex / Photos';
  const steps = [
    {
      name: 'Upload',
      preset() {
        setScreen(PHOTOS, [['thumb', 'front']]);
        setDisk(['front-desk.jpg', 'thumb.webp'], false);
        setDb(1, false);
        setApp(false, 'ready');
      },
      actions: [
        {
          caption: 'The user drops a photo on Photos. The file browser sends it to the HTTP API.',
          focus: ['page', 'app'],
          bubble: ['page', 'FileBrowser', 'POST /cabinet/entries'],
          before: () => setScreen(PHOTOS, [['thumb', 'front'], ['progress', 'store']]),
          send: [{ wire: 'pageApp', label: 'storefront.jpg', color: '#fff' }],
        },
        {
          caption: 'Your authorizer allows it. Then cabinet checks the rules of the folder: Photos accepts images.',
          focus: ['app'],
          bubble: ['app', 'cabinet', 'accepts [Image] · image · ok'],
          before: () => setApp(true, 'checking rules'),
        },
        {
          caption: 'It stores the file on the disk, in a directory of its own.',
          focus: ['app', 'disk'],
          bubble: ['app', 'cabinet', 'put cabinet/01JF…/storefront.jpg'],
          send: [{ wire: 'appDisk', label: 'storefront.jpg', color: '#7fd1ff' }],
          after: () => setDisk([...files, 'storefront.jpg']),
        },
        {
          caption: 'It adds a row to cabinet_files, and an entry with the folder path to cabinet_entries.',
          focus: ['app', 'db'],
          bubble: ['app', 'cabinet', 'folder = contacts/42/photos'],
          send: [{ wire: 'appDb', label: 'INSERT', color: '#ffde59' }],
          after: () => setDb(2),
        },
        {
          caption: 'The API answers with the entry. The tile shows the file.',
          focus: ['app', 'page'],
          send: [{ wire: 'pageApp', label: '201 · entry', color: '#8ff0a4', back: true }],
          after: () => {
            setApp(false, 'ready');
            setScreen(PHOTOS, [['thumb', 'front'], ['file', 'store']]);
          },
        },
      ],
    },
    {
      name: 'Variant',
      preset() {
        setScreen(PHOTOS, [['thumb', 'front'], ['file', 'store']]);
        setDisk(['front-desk.jpg', 'thumb.webp', 'storefront.jpg'], false);
        setDb(2, false);
        setApp(false, 'ready');
      },
      actions: [
        {
          caption: 'The tile needs a thumbnail. The browser asks for the variant by its name.',
          focus: ['page', 'app'],
          bubble: ['page', 'FileBrowser', 'GET …/variants/thumb'],
          send: [{ wire: 'pageApp', label: 'variants/thumb', color: '#fff' }],
        },
        {
          caption: 'The name is in your Variant enum. Native reads the original from the disk.',
          focus: ['app', 'disk'],
          bubble: ['app', 'transform::Native', 'Variant::Thumb · cover(320, 320)'],
          before: () => setApp(true, 'resizing'),
          send: [{ wire: 'appDisk', label: 'storefront.jpg', color: '#7fd1ff', back: true }],
        },
        {
          caption: 'It resizes the image in your binary, and stores thumb.webp next to the original.',
          focus: ['app', 'disk'],
          bubble: ['app', 'transform::Native', 'put cabinet/01JF…/thumb.webp'],
          send: [{ wire: 'appDisk', label: 'thumb.webp', color: '#ff8fc8' }],
          after: () => setDisk([...files, 'thumb.webp']),
        },
        {
          caption: 'The tile shows the thumbnail. The next request reads the stored file. Imgproxy and Cloudflare store nothing.',
          focus: ['app', 'page'],
          send: [{ wire: 'pageApp', label: '200 · image/webp', color: '#8ff0a4', back: true }],
          after: () => {
            setApp(false, 'ready');
            setScreen(PHOTOS, [['thumb', 'front'], ['thumb', 'store']]);
          },
        },
      ],
    },
    {
      name: 'Link',
      preset() {
        setScreen('contacts / Globex / Videos', []);
        setDisk(['front-desk.jpg', 'thumb.webp', 'storefront.jpg', 'thumb.webp'], false);
        setDb(2, false);
        setApp(false, 'ready');
      },
      actions: [
        {
          caption: 'The user pastes a YouTube link into Videos. The browser sends the URL.',
          focus: ['page', 'app'],
          bubble: ['page', 'FileBrowser', 'POST /cabinet/links'],
          send: [{ wire: 'pageApp', label: 'youtu.be/Acme-Tour01', color: '#fff' }],
        },
        {
          caption: 'The YouTube source finds the video ID. Videos accepts video, and a YouTube video is a video.',
          focus: ['app'],
          bubble: ['app', 'YouTube::parse', 'Acme-Tour01 · Kind::Video'],
          before: () => setApp(true, 'resolving'),
        },
        {
          caption: "Cabinet asks YouTube's oEmbed endpoint for the title and the thumbnail. It needs no API key.",
          focus: ['app', 'yt'],
          bubble: ['yt', 'youtube.com', 'GET /oembed?url=…'],
          send: [
            { wire: 'appYt', label: 'oEmbed', color: '#fff' },
            { wire: 'appYt', label: 'title · thumbnail', color: '#8ff0a4', back: true },
          ],
        },
        {
          caption: 'It stores the ID and what YouTube said. Nothing goes to the disk.',
          focus: ['app', 'db'],
          bubble: ['app', 'cabinet', 'source = youtube · no file'],
          send: [{ wire: 'appDb', label: 'INSERT', color: '#ffde59' }],
          after: () => setDb(3),
        },
        {
          caption: "The tile shows the thumbnail with a play badge. The player comes from the source's own template.",
          focus: ['app', 'page'],
          send: [{ wire: 'pageApp', label: '201 · entry', color: '#8ff0a4', back: true }],
          after: () => {
            setApp(false, 'ready');
            setScreen('contacts / Globex / Videos', [['video', 'tour']]);
          },
        },
      ],
    },
    {
      name: 'List',
      preset() {
        setScreen('contacts / Globex', [], 'loading…');
        setDisk(['front-desk.jpg', 'thumb.webp', 'storefront.jpg', 'thumb.webp'], false);
        setDb(3, false);
        setApp(false, 'ready');
      },
      actions: [
        {
          caption: 'The user opens the folder of the contact. The browser lists it.',
          focus: ['page', 'app'],
          bubble: ['page', 'FileBrowser', 'GET /cabinet/folders?path=contacts/42'],
          send: [{ wire: 'pageApp', label: 'contacts/42', color: '#fff' }],
        },
        {
          caption: 'The fixed folders come from your code. Cabinet does not read the database for them.',
          focus: ['app'],
          bubble: ['app', 'cabinet', 'ContactFolder::all() · 4 fixed'],
          before: () => setApp(true, 'listing'),
        },
        {
          caption: 'The folders that users made, and all entries, come from the database.',
          focus: ['app', 'db'],
          bubble: ['app', 'cabinet', 'cabinet_folders · cabinet_entries'],
          send: [
            { wire: 'appDb', label: 'SELECT', color: '#fff' },
            { wire: 'appDb', label: '1 dynamic folder', color: '#ffde59', back: true },
          ],
        },
        {
          caption: 'The browser shows the four fixed folders with a lock, and the folder that a user made.',
          focus: ['app', 'page'],
          send: [{ wire: 'pageApp', label: 'Listing', color: '#8ff0a4', back: true }],
          after: () => {
            setApp(false, 'ready');
            setScreen('contacts / Globex', [['fixed', 'Photos'], ['fixed', 'Docs'], ['fixed', 'Videos'], ['fixed', 'Logo'], ['dynamic', '2026']]);
          },
          hold: 2400,
        },
      ],
    },
  ];

  let run = 0;
  let paused = false;
  let visible = false;

  async function hold(ms, current) {
    let left = ms;
    while (left > 0) {
      await wait(50);
      if (current !== run) throw new Jump();
      if (visible && !paused) left -= 50;
    }
  }

  // On a narrow screen the scene scrolls sideways: keep the bubble and the message in view.
  let bubbleX = null;
  function follow(route) {
    const x = project(...pointOn(route, 0.5))[0];
    centerOn(bubbleX === null ? x : (x + bubbleX) / 2);
  }
  function centerOn(x) {
    if (scroller.scrollWidth <= scroller.clientWidth + 1) return;
    const viewBox = svg.viewBox.baseVal;
    const px = ((x - viewBox.x) / viewBox.width) * svg.getBoundingClientRect().width;
    scroller.scrollTo({ left: px - scroller.clientWidth / 2, behavior: 'smooth' });
  }

  async function send(message, current) {
    const route = message.back ? [...routes[message.wire]].reverse() : routes[message.wire];
    follow(route);
    wires[message.wire].classList.add('active');
    const node = el('g', { class: 'iso-packet' }, overlay);
    const cube = el('g', {}, node);
    box(cube, [-0.24, -0.24, 0], [0.24, 0.24, 0.48], { top: message.color, left: message.color, right: message.color });
    el('polygon', { points: pts([[-0.24, 0.24, 0], [0.24, 0.24, 0], [0.24, 0.24, 0.48], [-0.24, 0.24, 0.48]]), fill: '#000', 'fill-opacity': 0.25 }, cube);
    el('polygon', { points: pts([[0.24, -0.24, 0], [0.24, 0.24, 0], [0.24, 0.24, 0.48], [0.24, -0.24, 0.48]]), fill: '#000', 'fill-opacity': 0.1 }, cube);
    sticker(node, [0, -48], message.label, message.color);
    const duration = message.ms ?? TRAVEL;
    let elapsed = 0;
    let last = performance.now();
    try {
      await new Promise((resolve, reject) => {
        const frame = (now) => {
          if (current !== run) return reject(new Jump());
          if (visible && !paused) elapsed += now - last;
          last = now;
          const t = Math.min(elapsed / duration, 1);
          const [x, y] = project(...pointOn(route, ease(t)));
          node.setAttribute('transform', `translate(${x} ${y})`);
          if (t < 1) requestAnimationFrame(frame);
          else resolve();
        };
        requestAnimationFrame(frame);
      });
    } finally {
      node.remove();
      wires[message.wire].classList.remove('active');
    }
  }

  function say(stepIndex, text) {
    badge.textContent = `Step ${stepIndex + 1} of ${steps.length} · ${steps[stepIndex].name}`;
    stepButtons.forEach((button, i) => button.setAttribute('aria-current', String(i === stepIndex)));
    caption.classList.remove('in');
    void caption.offsetWidth;
    caption.textContent = text;
    caption.classList.add('in');
  }

  async function act(stepIndex, action, current) {
    say(stepIndex, action.caption);
    spotlight(action.focus);
    if (action.bubble) {
      bubble(...action.bubble);
      bubbleX = anchors[action.bubble[0]][0];
      centerOn(bubbleX);
    } else {
      bubbleNode?.remove();
      bubbleNode = null;
      bubbleX = null;
    }
    action.before?.();
    await hold(action.send ? READ : READ + 400, current);
    for (const message of action.send ?? []) await send(message, current);
    action.after?.();
    await hold(action.hold ?? SEE, current);
  }

  async function play(from) {
    const current = ++run;
    overlay.replaceChildren();
    bubbleNode = null;
    try {
      for (let index = from; ; index = (index + 1) % steps.length) {
        steps[index].preset();
        for (const action of steps[index].actions) await act(index, action, current);
        await hold(BETWEEN_STEPS, current);
      }
    } catch (error) {
      if (!(error instanceof Jump)) throw error;
    }
  }

  /** Reduced motion: the state at the end of a step, with its caption. */
  function still(index) {
    steps[index].preset();
    const actions = steps[index].actions;
    for (const action of actions) {
      action.before?.();
      action.after?.();
    }
    const last = actions.at(-1);
    say(index, last.caption);
    spotlight(last.focus);
    const withBubble = [...actions].reverse().find((action) => action.bubble);
    overlay.replaceChildren();
    if (withBubble) bubble(...withBubble.bubble);
  }

  stepButtons.forEach((button, index) =>
    button.addEventListener('click', () => {
      if (reducedMotion) return still(index);
      paused = false;
      pauseButton.setAttribute('aria-pressed', 'false');
      root.classList.remove('paused');
      play(index);
    }),
  );
  pauseButton.addEventListener('click', () => {
    paused = !paused;
    pauseButton.setAttribute('aria-pressed', String(paused));
    root.classList.toggle('paused', paused);
  });

  if (reducedMotion) {
    pauseButton.hidden = true;
    still(0);
    return;
  }

  steps[0].preset();
  say(0, steps[0].actions[0].caption);
  let started = false;
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    if (visible && !started) {
      started = true;
      play(0);
    }
  }, { threshold: 0.35 }).observe(root);
}

shortCode();
reveal();
hero();
features();
flow();
docsMenu();
