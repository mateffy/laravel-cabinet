// The figures of the landing page. Each figure shows one idea of its section. A figure plays
// by itself while it is on screen, until the reader uses its controls. With reduced motion,
// nothing plays: the HTML shows a complete state, and the controls still work.
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)').matches;
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];

/** Plays `steps` in a loop while `element` is visible, until the returned function is called. */
function autoplay(element, steps, { delay = 2400, threshold = 0.35, loop = true } = {}) {
  let visible = false;
  let stopped = reducedMotion;
  let started = false;
  let wake = null;
  const pause = async (ms) => {
    await wait(ms);
    while (!visible && !stopped) await new Promise((resolve) => (wake = resolve));
  };
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    if (visible) {
      wake?.();
      wake = null;
    }
    if (!visible || started || stopped) return;
    started = true;
    (async () => {
      do {
        for (const step of steps) {
          await pause(step.delay ?? delay);
          if (stopped) return;
          step.run();
        }
      } while (loop && !stopped);
    })();
  }, { threshold }).observe(element);
  return () => (stopped = true);
}

function replay(node, className) {
  node.classList.remove(className);
  void node.offsetWidth;
  node.classList.add(className);
}

function say(node, html) {
  node.innerHTML = html;
  replay(node, 'in');
}

function press(buttons, active) {
  for (const button of buttons) button.setAttribute('aria-pressed', String(button === active));
}

const escape = (text) => text.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

const PHOTO = '<svg class="photo" viewBox="0 0 80 60" preserveAspectRatio="xMidYMid slice" aria-hidden="true"><rect width="80" height="60" fill="#7fd1ff"/><circle cx="60" cy="16" r="8" fill="#ffde59" stroke="#000" stroke-width="2"/><path d="M0 44 L22 26 L38 40 L52 30 L80 48 V60 H0 Z" fill="#8ff0a4" stroke="#000" stroke-width="2"/></svg>';
const STOREFRONT = '<svg class="photo" viewBox="0 0 80 60" preserveAspectRatio="xMidYMid slice" aria-hidden="true"><rect width="80" height="60" fill="#ff8fc8"/><rect x="14" y="18" width="52" height="42" fill="#fff8e7" stroke="#000" stroke-width="2"/><rect x="24" y="30" width="12" height="12" fill="#7fd1ff" stroke="#000" stroke-width="2"/><rect x="44" y="30" width="12" height="30" fill="#b8a6ff" stroke="#000" stroke-width="2"/></svg>';

// ---------------------------------------------------------------------------------------------
// General: short inline code stays on one line, and blocks fade in when they come into view.
function shortCode() {
  for (const code of $$(':not(pre) > code')) {
    if (code.textContent.length <= 24) code.classList.add('short');
  }
}

function reveal() {
  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      entry.target.classList.add('in');
      observer.unobserve(entry.target);
    }
  }, { rootMargin: '0px 0px -6% 0px' });
  $$('.reveal').forEach((item) => observer.observe(item));
}

// ---------------------------------------------------------------------------------------------
// Hero: each variant of the enum is a folder in the browser. Then a user makes a folder in
// Photos, and the new folder takes the rules of Photos.
function hero() {
  const root = $('[data-duo]');
  if (!root) return;
  const lines = $$('[data-line]', root);
  const crumbs = $('[data-crumbs]', root);
  const rules = $('[data-rules]', root);
  const grid = $('[data-grid]', root);
  const note = $('[data-duo-note]', root);
  const folders = grid.innerHTML;

  const folderSteps = [
    ['photos', 'Images only', 'Photos accepts images only. Each contact has this folder.'],
    ['documents', 'PDFs and documents only · up to 10 MB', 'Documents accepts PDFs and documents of up to 10 MB.'],
    ['videos', 'Videos only', 'Videos accepts uploaded videos, and links to YouTube and Vimeo videos.'],
    ['logo', 'Images only · one file', 'Logo holds one image. A new logo replaces the old one.'],
  ];

  const show = ([name, hint, text]) => {
    lines.forEach((line) => line.classList.toggle('on', line.dataset.line === name));
    $$('[data-tile]', grid).forEach((tile) => tile.classList.toggle('on', tile.dataset.tile === name));
    rules.innerHTML = `<span>${hint}</span><small>fixed folder</small>`;
    say(note, text);
  };
  const openPhotos = () => {
    lines.forEach((line) => line.classList.remove('on'));
    crumbs.innerHTML = '<b>Acme Corp</b><span>/</span><b class="in">Photos</b>';
    rules.innerHTML = '<span>Images only</span><small>fixed folder</small>';
    grid.innerHTML = `<div class="ftile in"><div class="art">${PHOTO}</div><b>Office.jpg</b></div><div class="ftile in"><div class="art">${STOREFRONT}</div><b>Storefront.jpg</b></div>`;
    say(note, 'The user opens Photos. It has two images.');
  };
  const makeFolder = () => {
    grid.insertAdjacentHTML('afterbegin', '<div class="ftile user in"><div class="art"><i class="ico-folder"></i></div><b>Site visit 2026</b><small>made by a user</small></div>');
    say(note, 'The user makes the folder Site visit 2026. It accepts images only, as Photos does.');
  };
  const back = () => {
    crumbs.innerHTML = '<b>Acme Corp</b>';
    grid.innerHTML = folders;
    rules.innerHTML = '<span>Select a folder to see its rules.</span>';
    say(note, 'Each variant of the enum is a folder that every contact has. The lock shows that users cannot rename or delete it.');
  };

  autoplay(root, [
    ...folderSteps.map((step) => ({ run: () => show(step), delay: 2300 })),
    { run: openPhotos, delay: 2600 },
    { run: makeFolder, delay: 1800 },
    { run: back, delay: 3200 },
  ], { threshold: 0.3 });
}

// ---------------------------------------------------------------------------------------------
// 01 Folders: a tree with the three types of folder. Saving a contact adds its folder and its
// fixed folders at once. Making a folder adds a user folder that takes the rules above it.
function tree() {
  const root = $('[data-tree]');
  if (!root) return;
  const list = $('[data-tree-root]', root);
  const note = $('[data-tree-note]', root);
  const buttons = { contact: $('[data-act=contact]', root), folder: $('[data-act=folder]', root) };
  const initial = list.innerHTML;
  const fixed = [
    ['Photos', 'Images only'],
    ['Documents', 'PDFs and documents only · up to 10 MB'],
    ['Videos', 'Videos only'],
    ['Logo', 'Images only · one file'],
  ];
  let folderStep = 0;

  const node = (type, name, extra = '') => `<div class="node ${type} new"><span class="name">${name}</span><span class="badge ${type}">${type}</span>${extra}</div>`;
  const findNode = (name, within = list) => $$('.node', within).find((n) => $('.name', n)?.textContent === name);
  const childList = (li) => {
    let ul = $(':scope > ul', li);
    if (!ul) {
      ul = document.createElement('ul');
      li.append(ul);
    }
    return ul;
  };
  const add = (parentNode, html) => {
    const li = document.createElement('li');
    li.innerHTML = html;
    childList(parentNode.parentElement).append(li);
  };

  const actions = {
    contact() {
      const contacts = findNode('contacts');
      add(contacts, node('model', 'Vandelay Industries', '<span class="path">contacts/3</span>')
        + `<ul>${fixed.map(([name, rule]) => `<li>${node('fixed', name, `<span class="rule">${rule}</span>`)}</li>`).join('')}</ul>`);
      buttons.contact.disabled = true;
      say(note, 'Vandelay Industries is saved as contact 3. Its folder <code>contacts/3</code> and its four fixed folders exist at once.');
    },
    folder() {
      if (folderStep === 0) {
        add(findNode('Site visit 2026'), node('user', 'Day 1', '<span class="rule inherited">Images only, from Photos</span>'));
        say(note, 'A user makes Day 1 in Site visit 2026. It uses the rules of Photos, the nearest fixed folder: images only.');
      } else {
        add(findNode('Documents'), node('user', 'Scans', '<span class="rule">PDFs only · up to 10 MB</span>'));
        buttons.folder.disabled = true;
        say(note, 'Your code makes Scans in Documents with a stricter rule: PDFs only. A user folder can make the rules stricter, but not wider.');
      }
      folderStep += 1;
    },
    reset() {
      list.innerHTML = initial;
      folderStep = 0;
      buttons.contact.disabled = false;
      buttons.folder.disabled = false;
      say(note, 'Push a button above to save a contact or to make a folder.');
    },
  };

  const stop = autoplay(root, [
    { run: actions.contact, delay: 1400 },
    { run: actions.folder, delay: 3600 },
    { run: actions.folder, delay: 3600 },
    { run: actions.reset, delay: 4800 },
  ], { threshold: 0.4 });
  for (const [name, run] of Object.entries(actions)) {
    $(`[data-act=${name}]`, root).addEventListener('click', () => {
      stop();
      run();
    });
  }
}

// ---------------------------------------------------------------------------------------------
// 02 Rules: each entry against each folder. The answer is the one the HTTP API gives, with the
// message of the crate, checked in its order: kind, then source, then size.
function matrix() {
  const root = $('[data-matrix]');
  if (!root) return;
  const body = $('[data-matrix-body]', root);
  const verdict = $('[data-verdict]', root);
  const folders = [
    { key: 'photos', label: 'Photos', accepts: ['image'] },
    { key: 'documents', label: 'Documents', accepts: ['pdf', 'document'], max: 10 },
    { key: 'videos', label: 'Videos', accepts: ['video'], sources: ['disk', 'youtube', 'vimeo'] },
    { key: 'logo', label: 'Logo', accepts: ['image'], single: true },
  ];
  const entries = [
    { name: 'storefront.jpg', meta: 'image · 2.4 MB', kind: 'image', source: 'disk', size: 2.4 },
    { name: 'offer.pdf', meta: 'pdf · 1.1 MB', kind: 'pdf', source: 'disk', size: 1.1 },
    { name: 'scan.pdf', meta: 'pdf · 14.2 MB', kind: 'pdf', source: 'disk', size: 14.2 },
    { name: 'tour.mp4', meta: 'video · 38.0 MB', kind: 'video', source: 'disk', size: 38 },
    { name: 'https://youtu.be/aqz-KE-bpKQ', meta: 'video · youtube', kind: 'video', source: 'youtube' },
    { name: 'spotify:track:4uLU6hMCjMI75M1A2tKUQC', meta: 'audio · link', kind: 'audio', source: 'link' },
  ];
  const check = (entry, folder) => {
    if (!folder.accepts.includes(entry.kind)) return `this folder accepts ${folder.accepts.join(', ')}, not ${entry.kind}`;
    if (folder.sources && !folder.sources.includes(entry.source)) return `this folder accepts entries from ${folder.sources.join(', ')}, not from ${entry.source}`;
    if (folder.max && entry.size > folder.max) return `this folder accepts files of up to ${folder.max.toFixed(1)} MB, and this file has ${entry.size.toFixed(1)} MB`;
    return null;
  };

  body.innerHTML = entries.map((entry, row) => `<tr><th scope="row"><b>${escape(entry.name)}</b><small>${entry.meta}</small></th>${folders.map((folder, col) => {
    const refused = check(entry, folder);
    const swap = !refused && folder.single;
    const kind = refused ? 'no' : swap ? 'swap' : 'yes';
    const label = `${entry.name} in ${folder.label}: ${refused ? 'refused' : 'added'}`;
    return `<td><button type="button" class="cell ${kind}" data-row="${row}" data-col="${col}" aria-pressed="false" aria-label="${escape(label)}"><span aria-hidden="true">${refused ? '✕' : swap ? '⇄' : '✓'}</span></button></td>`;
  }).join('')}</tr>`).join('');
  const cells = $$('.cell', body);

  const select = (row, col) => {
    const entry = entries[row];
    const folder = folders[col];
    const refused = check(entry, folder);
    const request = `${entry.source === 'disk' ? 'POST /cabinet/entries' : 'POST /cabinet/links'} · ${escape(entry.name)} → contacts/1/${folder.key}`;
    let status = '<span class="st yes">201</span>';
    let message = `added to ${folder.label}`;
    if (refused) {
      status = '<span class="st no">422</span>';
      message = refused;
    } else if (folder.single) {
      status = '<span class="st meh">201</span>';
      message = 'added to Logo. The old logo is deleted, and the response gives its ID in "replaced".';
    }
    say(verdict, `${status}<span class="req">${request}</span><span class="msg">${escape(message)}</span>`);
    press(cells, cells[row * folders.length + col]);
  };
  select(1, 0);

  const stop = autoplay(root, [[2, 1], [4, 2], [5, 2], [0, 3], [3, 0], [1, 0]].map(([row, col]) => ({ run: () => select(row, col), delay: 2800 })));
  body.addEventListener('click', (event) => {
    const cell = event.target.closest('.cell');
    if (!cell) return;
    stop();
    select(Number(cell.dataset.row), Number(cell.dataset.col));
  });
}

// ---------------------------------------------------------------------------------------------
// 03 Contents: an input, what the user sees, and the columns of its row in cabinet_entries.
function contents() {
  const root = $('[data-contents]');
  if (!root) return;
  const inputs = $('[data-inputs]', root);
  const preview = $('[data-preview]', root);
  const caption = $('[data-caption]', root);
  const stored = $('[data-stored]', root);
  const note = $('[data-contents-note]', root);
  const items = [
    {
      label: 'Upload', input: 'storefront.jpg', art: STOREFRONT, title: 'storefront.jpg', sub: 'image · 2.4 MB',
      row: { source: 'disk', kind: 'image', file: 'cabinet/01JF8Q…/original.jpg', external_id: null, record: null }, hl: 'file',
      note: 'An upload goes to the disk of your app. The entry points to the stored file.',
    },
    {
      label: 'YouTube link', input: 'https://youtu.be/aqz-KE-bpKQ', art: PHOTO, play: true, title: 'Big Buck Bunny', sub: 'video · youtube',
      row: { source: 'youtube', kind: 'video', file: null, external_id: 'aqz-KE-bpKQ', record: null }, hl: 'external_id',
      note: 'Cabinet stores the video ID. It gets the title and the thumbnail from YouTube oEmbed, without an API key. The player uses youtube-nocookie.com.',
    },
    {
      label: 'Vimeo link', input: 'https://vimeo.com/1084537', art: PHOTO, play: true, title: 'Big Buck Bunny', sub: 'video · vimeo',
      row: { source: 'vimeo', kind: 'video', file: null, external_id: '1084537', record: null }, hl: 'external_id',
      note: 'The same for Vimeo: the ID, and the title and the thumbnail from Vimeo oEmbed.',
    },
    {
      label: 'Link to an app', input: 'spotify:track:4uLU6hMCjMI75M1A2tKUQC', icon: '♪', title: 'spotify:track:4uLU6hMCjMI75M1A2tKUQC', sub: 'audio · link',
      row: { source: 'link', kind: 'audio', file: null, external_id: 'spotify:track:4uLU6hMCjMI75M1A2tKUQC', record: null }, hl: 'external_id',
      note: 'Cabinet stores the URI as text and never fetches it. You allow each scheme, such as <code>spotify</code>, and give it a kind.',
    },
    {
      label: 'Web link', input: 'https://acme.test/pricing', icon: '↗', title: 'acme.test/pricing', sub: 'link',
      row: { source: 'link', kind: 'link', file: null, external_id: 'https://acme.test/pricing', record: null }, hl: 'external_id',
      note: 'A web link. Its name is the host and the path. Cabinet does not fetch the page.',
    },
    {
      label: 'Model of your app', input: 'Contract 7', icon: '§', title: 'Service contract 2026', sub: 'record · /contracts/7',
      row: { source: 'record', kind: 'record', file: null, external_id: null, record: 'contract · 7' }, hl: 'record',
      note: 'A model of your app, next to the files. The entry opens <code>/contracts/7</code>, the URL that your model gives.',
    },
    {
      label: 'Refused', input: 'javascript:alert(1)', refused: true,
      note: 'No source accepts this URI, so the API refuses it with status 422. Only the schemes that you allow can be stored.',
    },
  ];

  inputs.innerHTML = items.map((item, i) => `<li><button type="button" aria-pressed="${i === 0}" data-i="${i}"><small>${item.label}</small><code>${escape(item.input)}</code></button></li>`).join('');
  const buttons = $$('button', inputs);

  const select = (i) => {
    const item = items[i];
    press(buttons, buttons[i]);
    if (item.refused) {
      preview.className = 'preview refused';
      preview.innerHTML = '<span class="icon">✕</span>';
      caption.innerHTML = `${escape(item.input)}<small>not added</small>`;
      stored.innerHTML = `<div class="error-box">422 · no source recognizes \`${escape(item.input)}\`</div>`;
    } else {
      preview.className = 'preview';
      preview.innerHTML = item.icon ? `<span class="icon">${item.icon}</span>` : item.art + (item.play ? '<span class="play"></span>' : '');
      caption.innerHTML = `${escape(item.title)}<small>${item.sub}</small>`;
      stored.innerHTML = `<dl class="kv in">${Object.entries(item.row).map(([key, value]) => `<dt>${key}</dt><dd class="${value === null ? 'null' : key === item.hl ? 'hl' : ''}">${value === null ? 'null' : escape(value)}</dd>`).join('')}</dl>`;
    }
    say(note, item.note);
  };

  const order = [1, 2, 3, 4, 5, 6, 0];
  const stop = autoplay(root, order.map((i) => ({ run: () => select(i), delay: 3400 })));
  inputs.addEventListener('click', (event) => {
    const button = event.target.closest('button');
    if (!button) return;
    stop();
    select(Number(button.dataset.i));
  });
}

// ---------------------------------------------------------------------------------------------
// 04 Images: the part of the original that each size uses, and the size it gets. The math is
// the math of the crate: cover crops, contain and width keep the ratio, and nothing grows.
function sizes() {
  const root = $('[data-sizes]');
  if (!root) return;
  const mask = $('[data-mask]', root);
  const dims = $('[data-dims]', root);
  const note = $('[data-sizes-note]', root);
  const outs = $$('[data-size]', root);
  const origButtons = $$('[data-orig]', root);
  const specs = {
    thumb: { fit: 'cover', w: 320, h: 320 },
    large: { fit: 'contain', w: 1280, h: 1280 },
    hero: { fit: 'width', w: 1920 },
  };
  const LARGEST = 1920;
  let original = [2400, 1600];
  let current = 'thumb';

  const compute = (spec, [W, H]) => {
    if (spec.fit === 'cover') {
      const scale = Math.max(spec.w / W, spec.h / H);
      const cw = spec.w / scale;
      const ch = spec.h / scale;
      return { out: [spec.w, spec.h], crop: [(W - cw) / 2 / W, (H - ch) / 2 / H, cw / W, ch / H] };
    }
    const scale = spec.fit === 'contain' ? Math.min(spec.w / W, spec.h / H, 1) : Math.min(spec.w / W, 1);
    return { out: [Math.round(W * scale), Math.round(H * scale)], crop: [0, 0, 1, 1], kept: scale === 1 };
  };

  const render = () => {
    for (const button of outs) {
      const [w, h] = compute(specs[button.dataset.size], original).out;
      $('[data-out-dims]', button).textContent = `${w} × ${h}`;
      const box = $('.box i', button);
      box.style.width = `${Math.max(5, (w / LARGEST) * 84)}px`;
      box.style.height = `${Math.max(5, (h / LARGEST) * 84)}px`;
    }
    const result = compute(specs[current], original);
    const [x, y, w, h] = result.crop;
    Object.assign(mask.style, { left: `${x * 100}%`, top: `${y * 100}%`, width: `${w * 100}%`, height: `${h * 100}%` });
    mask.dataset.label = w < 1 || h < 1 ? `${current} · crop` : `${current} · whole image`;
    dims.textContent = `storefront.jpg · ${original[0]} × ${original[1]}`;
    const [ow, oh] = result.out;
    const texts = {
      thumb: 'Thumb fills a square of 320 × 320. Cabinet crops the sides of the original.',
      large: result.kept
        ? `The original is smaller than 1280 × 1280. Large stays ${ow} × ${oh}: cabinet does not make it larger.`
        : `Large fits inside 1280 × 1280 and keeps the aspect ratio: ${ow} × ${oh}.`,
      hero: result.kept
        ? `The original is narrower than 1920 pixels. Hero stays ${ow} × ${oh}.`
        : `Hero is 1920 pixels wide. The height follows the aspect ratio: ${ow} × ${oh}.`,
    };
    say(note, texts[current]);
    press(outs, outs.find((b) => b.dataset.size === current));
  };

  const stop = autoplay(root, [
    { run: () => ((current = 'large'), render()) },
    { run: () => ((current = 'hero'), render()) },
    { run: () => ((original = [640, 427]), press(origButtons, origButtons[1]), render()) },
    { run: () => ((current = 'large'), render()) },
    { run: () => ((current = 'thumb'), render()) },
    { run: () => ((original = [2400, 1600]), press(origButtons, origButtons[0]), render()) },
  ], { delay: 2800 });
  for (const button of outs) {
    button.addEventListener('click', () => {
      stop();
      current = button.dataset.size;
      render();
    });
  }
  for (const button of origButtons) {
    button.addEventListener('click', () => {
      stop();
      original = button.dataset.orig.split('x').map(Number);
      press(origButtons, button);
      render();
    });
  }
  render();

  // Who makes the sizes: the URL that entry.url() returns, and what is stored.
  const makers = {
    native: {
      url: '/cabinet/entries/01JF8Q…/variants/<span class="hl">thumb</span>',
      who: 'Your app, with <code>Native</code>, on the first request for the size. <code>laravel cabinet:variants</code> makes them before.',
      store: '<code>cabinet/01JF8Q…/thumb.webp</code>, next to the original',
    },
    imgproxy: {
      url: 'https://img.acme.test/kW3x…/<span class="hl">rs:fill:320:320</span>/aHR0cHM6Ly9hY21l….<span class="hl">webp</span>',
      who: 'Your imgproxy server, when the browser loads the URL. Cabinet signs the URL with your key and salt.',
      store: 'Nothing on your disk. The original must have a URL that imgproxy can load.',
    },
    cloudflare: {
      url: 'https://acme.test/cdn-cgi/image/<span class="hl">width=320,height=320,fit=cover,format=webp</span>/https://acme.test/storage/cabinet/01JF8Q…/original.jpg',
      who: 'Cloudflare Images, when the browser loads the URL.',
      store: 'Nothing on your disk. The original must have a URL that Cloudflare can load.',
    },
  };
  const makerButtons = $$('[data-maker]', root);
  for (const button of makerButtons) {
    button.addEventListener('click', () => {
      const maker = makers[button.dataset.maker];
      press(makerButtons, button);
      $('[data-maker-url]', root).innerHTML = maker.url;
      $('[data-maker-who]', root).innerHTML = maker.who;
      $('[data-maker-store]', root).innerHTML = maker.store;
      replay($('[data-maker-out]', root), 'in');
      shortCode();
    });
  }
}

// ---------------------------------------------------------------------------------------------
// 05 Sharing: entries in folders point to one stored file. The file goes with its last entry.
function share() {
  const root = $('[data-share]');
  if (!root) return;
  const list = $('[data-entries]', root);
  const svg = $('[data-links]', root);
  const file = $('[data-stored-file]', root);
  const count = $('[data-count]', root);
  const note = $('[data-share-note]', root);
  const copyButton = $('[data-act=copy]', root);
  const deleteButton = $('[data-act=delete]', root);
  const targets = ['shared/brand', 'contacts/2/photos'];
  let folders = ['contacts/1/photos'];
  let gone = false;

  const thumb = '<span class="thumb"><svg viewBox="0 0 80 60" preserveAspectRatio="xMidYMid slice" aria-hidden="true"><rect width="80" height="60" fill="#ff8fc8"/><rect x="14" y="18" width="52" height="42" fill="#fff8e7" stroke="#000" stroke-width="3"/></svg></span>';
  const draw = () => {
    const box = svg.getBoundingClientRect();
    if (!box.width) return;
    const to = file.getBoundingClientRect();
    const ty = to.top + to.height / 2 - box.top;
    svg.innerHTML = gone ? '' : $$('.entry:not(.out)', list).map((entry) => {
      const r = entry.getBoundingClientRect();
      const fy = r.top + r.height / 2 - box.top;
      return `<path d="M0 ${fy} C ${box.width * 0.5} ${fy}, ${box.width * 0.5} ${ty}, ${box.width} ${ty}"/>`;
    }).join('');
  };
  const render = (added) => {
    list.innerHTML = folders.map((folder) => `<div class="entry${folder === added ? ' in' : ''}">${thumb}<span><b>storefront.jpg</b><span>${folder}</span></span></div>`).join('')
      || '<p style="margin:0;font:400 13px var(--mono);color:var(--muted)">No entries.</p>';
    count.textContent = String(folders.length);
    count.nextSibling.textContent = folders.length === 1 ? ' entry uses this file' : ' entries use this file';
    file.classList.toggle('gone', gone);
    copyButton.disabled = gone || folders.length > targets.length;
    deleteButton.disabled = gone;
    requestAnimationFrame(draw);
  };

  const actions = {
    copy() {
      const next = targets.find((t) => !folders.includes(t));
      if (!next || gone) return;
      folders.push(next);
      render(next);
      say(note, `<code>copy_to</code> puts storefront.jpg in ${next}. The disk still has one copy of the file.`);
    },
    async delete() {
      if (gone) return;
      const [first] = folders;
      list.firstElementChild?.classList.add('out');
      await wait(reducedMotion ? 0 : 400);
      folders = folders.slice(1);
      if (folders.length === 0) {
        gone = true;
        say(note, `The entry in ${first} was the last one. Cabinet deletes the original and its sizes from the disk.`);
      } else {
        say(note, `The entry in ${first} is deleted. The file stays, because ${folders.length === 1 ? 'one entry uses' : `${folders.length} entries use`} it.`);
      }
      render();
    },
    reset() {
      folders = ['contacts/1/photos'];
      gone = false;
      render();
      say(note, 'One upload: one entry and one stored file.');
    },
  };

  const stop = autoplay(root, [
    { run: actions.copy, delay: 1600 },
    { run: actions.copy },
    { run: actions.delete, delay: 3000 },
    { run: actions.delete, delay: 3000 },
    { run: actions.delete, delay: 3000 },
    { run: actions.reset, delay: 3800 },
  ], { delay: 2600, threshold: 0.4 });
  for (const [name, run] of Object.entries(actions)) {
    $(`[data-act=${name}]`, root).addEventListener('click', () => {
      stop();
      run();
    });
  }
  addEventListener('resize', draw);
  render();
}

// ---------------------------------------------------------------------------------------------
// 06 Access: the function of the example, run on the chosen user, action and folder. The line
// that decides is marked.
function access() {
  const root = $('[data-access]');
  if (!root) return;
  const users = {
    guest: { name: 'Guest', user: null },
    ada: { name: 'Ada', user: { staff: true, admin: false } },
    grace: { name: 'Grace', user: { staff: true, admin: true } },
  };
  const state = { user: 'ada', action: 'Create', folder: 'shared/brand' };
  const lines = $$('[data-l]', root);
  const buttons = { user: $$('[data-user]', root), action: $$('[data-action]', root), folder: $$('[data-folder]', root) };

  const decide = () => {
    const { name, user } = users[state.user];
    if (!user) return { line: 'guest', allowed: false, why: 'Nobody is logged in.' };
    if (state.folder.startsWith('contacts/')) {
      return { line: 'contacts', allowed: user.staff, why: user.staff ? `${name} is staff.` : `${name} is not staff.` };
    }
    if (state.action === 'View') return { line: 'shared', allowed: true, why: 'All users who are logged in can view shared folders.' };
    return { line: 'shared', allowed: user.admin, why: user.admin ? `${name} is an admin.` : `${name} is not an admin. Only admins can change shared folders.` };
  };
  const request = () => ({
    View: `<b>GET</b>/cabinet/folders?path=${state.folder}`,
    Create: `<b>POST</b>/cabinet/entries · folder=${state.folder}`,
    Update: `<b>PATCH</b>/cabinet/entries/01JF8Q… · in ${state.folder}`,
    Delete: `<b>DELETE</b>/cabinet/entries/01JF8Q… · in ${state.folder}`,
  })[state.action];
  const render = () => {
    const result = decide();
    for (const line of lines) {
      line.classList.remove('yes', 'no');
      if (line.dataset.l === result.line) line.classList.add(result.allowed ? 'yes' : 'no');
    }
    $('[data-request]', root).innerHTML = request();
    const outcome = $('[data-outcome]', root);
    outcome.className = `outcome ${result.allowed ? 'yes' : 'no'}`;
    $('.code', outcome).textContent = result.allowed ? (state.action === 'Create' ? '201' : '200') : '403';
    $('[data-outcome-text]', root).textContent = `${result.allowed ? 'Allowed.' : 'Not allowed.'} ${result.why}`;
    replay(outcome, 'in');
    $('[data-outcome-browser]', root).innerHTML = result.allowed
      ? 'The file browser shows the result.'
      : 'The file browser shows the message <code>this action is not allowed</code>.';
    for (const [key, list] of Object.entries(buttons)) press(list, list.find((b) => b.dataset[key] === state[key]));
  };

  const combos = [
    { user: 'ada', action: 'View', folder: 'shared/brand' },
    { user: 'grace', action: 'Create', folder: 'shared/brand' },
    { user: 'guest', action: 'View', folder: 'contacts/1/photos' },
    { user: 'ada', action: 'Delete', folder: 'contacts/1/photos' },
    { user: 'ada', action: 'Create', folder: 'shared/brand' },
  ];
  const stop = autoplay(root, combos.map((combo) => ({ run: () => (Object.assign(state, combo), render()), delay: 3000 })));
  for (const [key, list] of Object.entries(buttons)) {
    for (const button of list) {
      button.addEventListener('click', () => {
        stop();
        state[key] = button.dataset[key];
        render();
      });
    }
  }
  render();
}

// ---------------------------------------------------------------------------------------------
// 07 React: screenshots of the real components, with the code that makes each one.
function shots() {
  const root = $('[data-shots]');
  if (!root) return;
  const img = $('[data-shot-img]', root);
  const text = $('[data-shot-text]', root);
  const code = $('[data-shot-code]', root);
  const s = (t) => `<span class="s">${t}</span>`;
  const n = (t) => `<span class="n">${t}</span>`;
  const data = {
    browser: { src: 'file-browser.jpg', w: 900, h: 602, alt: img.alt, text: text.innerHTML, code: code.innerHTML },
    picker: {
      src: 'file-picker.jpg', w: 960, h: 650,
      alt: 'The file picker dialog in the folder Photos. Two photos are selected. The footer shows 2 selected, up to 3, and the buttons Cancel and Pick.',
      text: 'A dialog with a file browser. The Pick button stays off until the selection is valid.',
      code: `&lt;${n('FilePicker')}\n    open={open}\n    onClose={() =&gt; setOpen(false)}\n    onPick={setPhotos}\n    root={${s('`contacts/')}\${contact.id}${s('`')}}\n    accept={[${s("'image'")}]}\n    max={${n('3')}}\n    title=${s('"Choose photos"')}\n/&gt;`,
    },
    input: {
      src: 'file-input.jpg', w: 480, h: 184,
      alt: 'The form field Photos with two chosen photos as cards, each with a remove button, and the button Choose files.',
      text: 'A form field. It shows the chosen entries as cards, and works with the form helper of Inertia.',
      code: `&lt;${n('FileInput')}\n    label=${s('"Photos"')}\n    value={photos}\n    onChange={(entries) =&gt; {\n        setPhotos(entries);\n        form.setData(${s("'photo_ids'")}, ids(entries));\n    }}\n    root={${s('`contacts/')}\${contact.id}${s('`')}}\n    accept={[${s("'image'")}]}\n    max={${n('3')}}\n/&gt;`,
    },
  };
  const buttons = $$('[data-shot]', root);
  for (const button of buttons) {
    button.addEventListener('click', () => {
      const shot = data[button.dataset.shot];
      press(buttons, button);
      Object.assign(img, { src: `/assets/shots/${shot.src}`, width: shot.w, height: shot.h, alt: shot.alt });
      text.innerHTML = shot.text;
      code.innerHTML = shot.code;
    });
  }
}

// ---------------------------------------------------------------------------------------------
// Reference: the menu marks the article you read, and shows how far you have read.
function referenceMenu() {
  const menu = $('[data-toc]');
  const docs = $('.doc-body');
  if (!menu || !docs) return;
  const links = $$('nav a', menu);
  const sections = links.map((link) => $(link.hash));
  const meter = $('[data-toc-meter]', menu);
  const pct = $('[data-toc-pct]', menu);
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

shortCode();
reveal();
hero();
tree();
matrix();
contents();
sizes();
share();
access();
shots();
referenceMenu();
