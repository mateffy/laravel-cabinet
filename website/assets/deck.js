// The landing page as a presentation. Each step of a part plays a short scene on the stage, with a
// pointer that does what a user does. A scene plays when its step comes to the middle of the
// screen. With reduced motion, a scene shows its last state at once.
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)').matches;
const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
const escape = (text) => String(text).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const frame = () => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
const store = {
  get(key) { try { return localStorage.getItem(key); } catch { return null; } },
  set(key, value) { try { localStorage.setItem(key, value); } catch { /* private mode */ } },
};

// ---------------------------------------------------------------------------------------------
// Pictures, drawn here so that the page has no image files for them.
const photo = (sky, back, front, sun = 32) => `<svg class="photo" viewBox="0 0 120 100" preserveAspectRatio="xMidYMid slice" aria-hidden="true"><rect width="120" height="100" fill="${sky}"/><circle cx="${sun}" cy="30" r="11" fill="#ffde59" stroke="#000" stroke-width="2"/><path d="M-2 62 Q30 48 62 60 T122 55 V102 H-2Z" fill="${back}" stroke="#000" stroke-width="2"/><path d="M-2 80 Q40 68 72 77 T122 74 V102 H-2Z" fill="${front}" stroke="#000" stroke-width="2"/></svg>`;
const P = {
  office: photo('#ff8fc8', '#8ff0a4', '#4fae6a', 36),
  team: photo('#ffb38a', '#8ff0a4', '#3f9f5a', 44),
  store: photo('#7fd1ff', '#b8a6ff', '#8a6fd8', 26),
  front: photo('#7fd1ff', '#ffde59', '#e0a93a', 84),
  video: photo('#b8a6ff', '#7fd1ff', '#3f8fcf', 70),
};
const LOGO_OLD = '<svg viewBox="0 0 40 40" aria-hidden="true"><rect width="40" height="40" fill="#ffde59"/><circle cx="20" cy="20" r="11" fill="#000"/></svg>';
const LOGO_NEW = '<svg viewBox="0 0 40 40" aria-hidden="true"><rect width="40" height="40" fill="#ff8fc8"/><path d="M20 7 L33 20 L20 33 L7 20Z" fill="#000"/></svg>';
const PDF = '<span class="ico pdf">PDF</span>';

// ---------------------------------------------------------------------------------------------
// The scene player.
class Stopped extends Error {}

function player(screen) {
  const body = $('.screen-body', screen);
  const url = $('[data-url]', screen);
  const caption = $('.caption', screen);
  const replay = $('.replay', screen);
  const cursor = document.createElement('div');
  cursor.className = 'cursor';
  cursor.innerHTML = '<svg viewBox="0 0 26 30" width="26" height="30" aria-hidden="true"><path d="M2 2 L2 24 L8 18 L12 28 L17 26 L13 16 L22 16 Z" fill="#fff" stroke="#000" stroke-width="2.5" stroke-linejoin="round"/></svg>';
  screen.append(cursor);
  let token = { alive: false };

  const context = (alive) => {
    const check = () => {
      if (!alive.alive) throw new Stopped();
    };
    const wait = async (ms) => {
      check();
      if (!reducedMotion) await new Promise((resolve) => setTimeout(resolve, ms));
      check();
    };
    const where = (element, x = 0.5, y = 0.5) => {
      const box = screen.getBoundingClientRect();
      const r = element.getBoundingClientRect();
      return [r.left - box.left + r.width * x, r.top - box.top + r.height * y];
    };
    const c = {
      wait,
      frame: async () => {
        await frame();
        check();
      },
      scene(html) {
        body.innerHTML = `<div class="scene">${html}</div>`;
        return body.firstElementChild;
      },
      url(text) {
        url.textContent = text;
      },
      async typeUrl(text, speed = 40) {
        url.textContent = '';
        for (const char of text) {
          url.textContent += char;
          await wait(speed);
        }
      },
      caption(text) {
        caption.textContent = text;
        caption.classList.toggle('on', Boolean(text));
      },
      async point(element, { x = 0.5, y = 0.5, fast = false } = {}) {
        const [px, py] = where(element, x, y);
        cursor.classList.toggle('fast', fast);
        cursor.style.setProperty('--cx', `${px}px`);
        cursor.style.setProperty('--cy', `${py}px`);
        await wait(fast ? 480 : 800);
      },
      async click(element, options) {
        if (element) await c.point(element, options);
        cursor.classList.remove('click');
        void cursor.offsetWidth;
        cursor.classList.add('click');
        await wait(260);
      },
      async type(element, text, speed = 45) {
        for (const char of text) {
          element.textContent += char;
          await wait(speed);
        }
      },
      // Drags `item` onto `target`: the pointer and the item move together.
      async drag(item, target) {
        await c.point(item, { y: 0.4 });
        await c.click();
        const from = item.getBoundingClientRect();
        const to = target.getBoundingClientRect();
        const [px, py] = where(target);
        item.style.transition = 'transform .75s cubic-bezier(.45, .05, .25, 1), opacity .3s';
        item.style.transform = `translate(${to.left + to.width / 2 - (from.left + from.width / 2)}px, ${to.top + to.height / 2 - (from.top + from.height / 2)}px)`;
        cursor.classList.remove('fast');
        cursor.style.setProperty('--cx', `${px}px`);
        cursor.style.setProperty('--cy', `${py}px`);
        await wait(800);
      },
      toast(scene, html, ok = true) {
        let toast = $('.toast', scene);
        if (!toast) {
          toast = document.createElement('div');
          toast.className = 'toast';
          scene.append(toast);
        }
        toast.classList.toggle('no', !ok);
        toast.innerHTML = html;
        toast.classList.remove('on');
        void toast.offsetWidth;
        toast.classList.add('on');
      },
    };
    return c;
  };

  return {
    async play(scene) {
      token.alive = false;
      token = { alive: true };
      const mine = token;
      replay.classList.remove('on');
      caption.classList.remove('on');
      cursor.style.removeProperty('--cx');
      cursor.style.removeProperty('--cy');
      try {
        await scene(context(mine));
        if (mine.alive) replay.classList.add('on');
      } catch (error) {
        if (!(error instanceof Stopped)) throw error;
      }
    },
    stop() {
      token.alive = false;
    },
    replay,
  };
}

// ---------------------------------------------------------------------------------------------
// The app of the scenes: a CRM with a contact page.
const TABS = ['Photos', 'Documents', 'Videos', 'Logo'];
function crm({ tab = 'Photos', hint = '', crumbs = '', who = '', logo = LOGO_OLD, area = '', title = 'Acme Corp', sub = 'Contact 1 · contacts/1' } = {}) {
  return `<div class="crm-head"><span class="avatar" data-avatar>${logo}</span><div><b>${title}</b><small>${sub}</small></div>${who ? `<span class="who" data-who>${who}</span>` : ''}</div>
    <div class="tabs">${TABS.map((t) => `<span class="${t === tab ? 'on' : ''}">${t}</span>`).join('')}</div>
    <div class="tools"><span class="tb" data-tb="folder">New folder</span><span class="tb" data-tb="upload">Upload</span><span class="tb" data-tb="link">Add link</span></div>
    ${crumbs ? `<div class="crumbs-line" data-crumbs>${crumbs}</div>` : ''}
    ${hint ? `<div class="hint" data-hint>${hint}</div>` : ''}
    <div class="area" data-area>${area}</div>`;
}
const tile = (name, sub, art, extra = '') => `<div class="tile ${extra}" data-name="${escape(name)}"><div class="art">${art}</div><b>${escape(name)}</b><small>${escape(sub)}</small></div>`;
const row = (name, sub, icon = PDF, extra = '') => `<div class="row ${extra}">${icon}<span><b>${escape(name)}</b><small>${escape(sub)}</small></span><span></span></div>`;
const chipAt = (html, style) => `<div class="chip" style="${style}">${html}</div>`;

async function dropRefused(c, scene, chip, area, message) {
  await c.drag(chip, area);
  area.dataset.drop = 'Drop to upload';
  area.classList.add('drop');
  await c.wait(450);
  area.classList.remove('drop');
  c.toast(scene, message, false);
  chip.style.transform = '';
  chip.classList.add('bounce');
  await c.wait(1900);
  chip.classList.add('fade');
}

// ---------------------------------------------------------------------------------------------
// Part 1: what you can build.
const BUILD = {
  async gallery(c) {
    c.url('crm.test/contacts/1');
    const s = c.scene(crm({ hint: 'Images only', area: '<div class="empty">No files yet.<br>Drop images here.</div>' })
      + chipAt('office.jpg <span class="stack">+2</span>', 'right:22px;top:70px'));
    const area = $('[data-area]', s);
    const chip = $('.chip', s);
    await c.wait(500);
    await c.drag(chip, area);
    area.dataset.drop = 'Drop to upload to Photos';
    area.classList.add('drop');
    await c.wait(600);
    chip.classList.add('fade');
    area.classList.remove('drop');
    const files = [['office.jpg', '2.1 MB', P.office], ['team-day.jpg', '3.4 MB', P.team], ['storefront.jpg', '2.4 MB', P.store]];
    area.innerHTML = `<div class="tiles">${files.map(([name, size]) => tile(name, size, '<div class="shimmer"></div><span class="bar"><i></i></span>', 'in')).join('')}</div>`;
    await c.frame();
    const tiles = $$('.tile', area);
    for (const [i, t] of tiles.entries()) {
      $('.bar i', t).style.width = '100%';
      await c.wait(380);
      if (i === tiles.length - 1) await c.wait(700);
    }
    tiles.forEach((t, i) => { $('.art', t).innerHTML = files[i][2]; });
    c.caption('3 uploads in contacts/1/photos');
  },

  async limits(c) {
    c.url('crm.test/contacts/1');
    const s = c.scene(crm({ tab: 'Documents', hint: 'PDFs and documents only · up to 10 MB', area: `<div class="rows">${row('contract-2025.pdf', 'pdf · 0.8 MB')}</div>` })
      + chipAt('scan.pdf <small>14.2 MB</small>', 'right:22px;top:66px')
      + chipAt('tour.mp4 <small>38.0 MB</small>', 'right:22px;top:104px')
      + chipAt('offer.pdf <small>1.1 MB</small>', 'right:22px;top:142px'));
    const area = $('[data-area]', s);
    const [scan, tour, offer] = $$('.chip', s);
    await c.point($('[data-hint]', s), { x: 0.3 });
    await c.wait(700);
    await dropRefused(c, s, scan, area, 'scan.pdf<small>this folder accepts files of up to 10.0 MB, and this file has 14.2 MB</small>');
    await dropRefused(c, s, tour, area, 'tour.mp4<small>this folder accepts pdf, document, not video</small>');
    await c.drag(offer, area);
    offer.classList.add('fade');
    $('.rows', area).insertAdjacentHTML('beforeend', row('offer.pdf', 'pdf · 1.1 MB', PDF, 'in'));
    c.toast(s, 'offer.pdf<small>added to Documents</small>');
    c.caption('Two refused, one added');
  },

  async logo(c) {
    c.url('crm.test/contacts/1');
    const s = c.scene(crm({ tab: 'Logo', hint: 'Images only · one file', area: `<div class="tiles">${tile('logo-2019.png', '256 × 256', LOGO_OLD)}</div>` })
      + chipAt('logo-2026.png', 'right:22px;top:70px'));
    const area = $('[data-area]', s);
    const chip = $('.chip', s);
    await c.wait(600);
    await c.drag(chip, area);
    chip.classList.add('fade');
    const old = $('.tile', area);
    old.classList.add('gone');
    $('.tiles', area).insertAdjacentHTML('beforeend', tile('logo-2026.png', '256 × 256', LOGO_NEW, 'in'));
    await c.wait(400);
    old.remove();
    const avatar = $('[data-avatar]', s);
    avatar.innerHTML = LOGO_NEW;
    avatar.classList.add('pop');
    c.toast(s, 'logo-2026.png<small>replaced logo-2019.png</small>');
    await c.point(avatar);
    c.caption('The page header shows the new logo');
  },

  async videos(c) {
    c.url('crm.test/contacts/1');
    const s = c.scene(crm({ tab: 'Videos', hint: 'Videos only', area: '<div data-link></div><div class="tiles" data-tiles></div>' }));
    const linkSpot = $('[data-link]', s);
    const tiles = $('[data-tiles]', s);
    const add = async (link, name, from) => {
      await c.click($('[data-tb=link]', s));
      linkSpot.innerHTML = '<div class="input focus" style="margin-bottom:10px"><span data-text></span><span class="caret"></span></div>';
      await c.type($('[data-text]', linkSpot), link, 28);
      await c.wait(300);
      linkSpot.innerHTML = '';
      tiles.insertAdjacentHTML('beforeend', tile(name, from, '<div class="shimmer"></div>', 'in'));
      const t = tiles.lastElementChild;
      await c.wait(900);
      $('.art', t).innerHTML = `${P.video}<span class="play"></span>`;
      return t;
    };
    const youtube = await add('https://youtu.be/aqz-KE-bpKQ', 'Big Buck Bunny', 'YouTube');
    await add('https://vimeo.com/1084537', 'Big Buck Bunny', 'Vimeo');
    await c.wait(400);
    await c.click(youtube);
    s.insertAdjacentHTML('beforeend', '<div class="modal-back"><div class="modal"><div class="modal-head">Big Buck Bunny <span>✕</span></div><div class="modal-body"><div class="player"><span class="play"></span><small>youtube-nocookie.com/embed/aqz-KE-bpKQ</small></div></div></div></div>');
    await c.frame();
    $('.modal-back', s).classList.add('on');
    c.caption('The player of YouTube, in the browser');
  },

  async folders(c) {
    c.url('crm.test/contacts/1');
    const photos = [['office.jpg', '2.1 MB', P.office], ['team-day.jpg', '3.4 MB', P.team], ['storefront.jpg', '2.4 MB', P.store]];
    const s = c.scene(crm({ crumbs: '<b>Photos</b>', hint: 'Images only', area: `<div class="tiles" data-tiles>${photos.map(([n, z, a]) => tile(n, z, a)).join('')}</div>` }));
    const tiles = $('[data-tiles]', s);
    await c.wait(400);
    await c.click($('[data-tb=folder]', s));
    tiles.insertAdjacentHTML('afterbegin', `<div class="tile in" data-folder><div class="art"><span class="ico folder"></span></div><div class="input focus" style="min-height:0;padding:1px 5px;font-size:12.5px"><span data-text></span><span class="caret"></span></div></div>`);
    const folder = $('[data-folder]', tiles);
    await c.type($('[data-text]', folder), 'Site visit 2026', 55);
    await c.wait(300);
    $('.input', folder).outerHTML = '<b>Site visit 2026</b><small>folder</small>';
    const [office, , store] = $$('.tile[data-name]', tiles);
    await c.click(office, { fast: true });
    office.classList.add('sel');
    await c.click(store, { fast: true });
    store.classList.add('sel');
    s.insertAdjacentHTML('beforeend', '<div class="chip" style="opacity:0">2 files</div>');
    const chip = s.lastElementChild;
    const box = s.getBoundingClientRect();
    const r = store.getBoundingClientRect();
    Object.assign(chip.style, { left: `${r.left - box.left + 10}px`, top: `${r.top - box.top + 20}px`, opacity: '1' });
    await c.drag(chip, folder);
    folder.classList.add('target');
    await c.wait(350);
    chip.classList.add('fade');
    office.classList.add('gone');
    store.classList.add('gone');
    folder.classList.remove('target');
    $('.art', folder).insertAdjacentHTML('beforeend', '<span class="badge-n">2</span>');
    await c.wait(500);
    office.remove();
    store.remove();
    await c.click(folder);
    await c.click(folder);
    $('[data-crumbs]', s).innerHTML = '<span>Photos</span><span>/</span><b class="in">Site visit 2026</b>';
    const hint = $('[data-hint]', s);
    hint.textContent = 'Images only · from Photos';
    hint.classList.add('in');
    tiles.innerHTML = tile('office.jpg', '2.1 MB', P.office, 'in') + tile('storefront.jpg', '2.4 MB', P.store, 'in');
    c.caption('The new folder keeps the rules of Photos');
  },

  async form(c) {
    c.url('crm.test/offers/create');
    const s = c.scene(`<div class="crm-head"><span class="avatar">${LOGO_NEW}</span><div><b>New offer</b><small>for Acme Corp</small></div></div>
      <div class="field"><label>Title</label><div class="input" data-title></div></div>
      <div class="field"><label>Files</label><div class="input" data-picked><span class="tb" data-choose>Choose files</span></div></div>
      <div class="form-foot"><span class="tb primary" data-save>Save offer</span></div>`);
    const title = $('[data-title]', s);
    await c.click(title, { x: 0.2 });
    title.classList.add('focus');
    await c.type(title, 'Shop fitting, phase 2', 45);
    title.classList.remove('focus');
    await c.click($('[data-choose]', s));
    const items = [['offer.pdf', 'pdf · 1.1 MB', PDF], ['contract-2025.pdf', 'pdf · 0.8 MB', PDF], ['storefront.jpg', 'image · 2.4 MB', P.store], ['office.jpg', 'image · 2.1 MB', P.office]];
    s.insertAdjacentHTML('beforeend', `<div class="modal-back"><div class="modal"><div class="modal-head">Choose files <span>✕</span></div>
      <div class="modal-body"><div class="crumbs-line" style="padding:0 0 10px"><b>Acme Corp</b></div><div class="tiles">${items.map(([n, z, a]) => tile(n, z, a)).join('')}</div></div>
      <div class="modal-foot"><span data-count>0 selected · up to 3</span><span class="tb">Cancel</span><span class="tb primary" data-pick>Pick</span></div></div></div>`);
    await c.frame();
    $('.modal-back', s).classList.add('on');
    await c.wait(400);
    const [offer, , store] = $$('.modal .tile', s);
    await c.click(offer, { fast: true });
    offer.classList.add('sel');
    $('[data-count]', s).textContent = '1 selected · up to 3';
    await c.click(store, { fast: true });
    store.classList.add('sel');
    $('[data-count]', s).textContent = '2 selected · up to 3';
    await c.click($('[data-pick]', s));
    $('.modal-back', s).remove();
    $('[data-picked]', s).insertAdjacentHTML('afterbegin', '<span class="picked in">offer.pdf ✕</span><span class="picked in">storefront.jpg ✕</span>');
    await c.wait(500);
    await c.click($('[data-save]', s));
    c.toast(s, 'Offer saved<small>The offer refers to 2 files of Acme Corp. The files stay where they are.</small>');
  },

  async portal(c) {
    c.url('portal.crm.test/files');
    const customers = [['Acme Corp', 'contacts/1'], ['Globex', 'contacts/2'], ['Vandelay Industries', 'contacts/3']];
    const s = c.scene(`<div class="crm-head"><span class="avatar">${LOGO_NEW}</span><div><b>Files</b><small>Customer portal</small></div><span class="who" data-who>Ann · staff</span></div>
      <div class="area" data-area><div class="rows">${customers.map(([n, p]) => row(n, p, '<span class="ico folder" style="margin-left:4px"></span>')).join('')}</div></div>`);
    const who = $('[data-who]', s);
    const rows = $$('.row', s);
    await c.point(who);
    c.caption('Ann is staff: she sees all customers');
    await c.wait(1600);
    await c.click(who);
    who.textContent = 'Nina · Globex';
    who.classList.add('swap');
    rows[0].style.opacity = '0';
    rows[2].style.opacity = '0';
    c.caption('Nina works for Globex: she sees only contacts/2');
    await c.wait(1800);
    c.caption('');
    await c.typeUrl('portal.crm.test/files/contacts/1', 45);
    $('[data-area]', s).innerHTML = '<div class="denied"><span class="code">403</span><p>this action is not allowed</p></div>';
    c.caption('Your access function said no');
  },

  async sizes(c) {
    c.url('crm.test/contacts/1/photos/storefront.jpg');
    const specs = [
      { name: 'thumb', rule: 'cover(320, 320)', out: [320, 320], crop: [1 / 6, 0, 2 / 3, 1], where: 'the list' },
      { name: 'large', rule: 'contain(1280, 1280)', out: [1280, 853], crop: [0, 0, 1, 1], where: 'the detail page' },
      { name: 'hero', rule: 'width(1920)', out: [1920, 1280], crop: [0, 0, 1, 1], where: 'the page header' },
    ];
    const s = c.scene(`<div class="sizes-scene"><div><div class="orig">${P.store}<div class="mask" data-mask></div></div><div class="dims">storefront.jpg · original · 2400 × 1600</div></div>
      <div class="outs">${specs.map((v) => `<div class="out" data-out="${v.name}"><div class="box"><i style="width:${Math.max(8, (v.out[0] / 1920) * 76)}px;height:${Math.max(8, (v.out[1] / 1920) * 76)}px">${P.store}</i></div><span><code>${v.name}</code><small>${v.rule}</small><b>${v.out[0]} × ${v.out[1]}</b><small>for ${v.where}</small></span></div>`).join('')}</div></div>`);
    const mask = $('[data-mask]', s);
    for (const v of specs) {
      const [x, y, w, h] = v.crop;
      Object.assign(mask.style, { left: `${x * 100}%`, top: `${y * 100}%`, width: `${w * 100}%`, height: `${h * 100}%` });
      mask.classList.add('on');
      const out = $(`[data-out=${v.name}]`, s);
      out.classList.add('on');
      await c.point(out);
      await c.wait(1300);
      out.classList.remove('on');
      out.classList.add('done');
    }
    mask.classList.remove('on');
    c.caption('Three sizes from one upload');
  },
};

// ---------------------------------------------------------------------------------------------
// Part 2: the code. The scenes show what each piece of code gives.
const CODE = {
  async folders(c, step) {
    c.url('crm.test/contacts/1');
    const s = c.scene(crm({ area: '<div class="tiles" data-tiles></div>' }).replace('<div class="tabs">', '<div class="tabs" style="display:none">'));
    const tiles = $('[data-tiles]', s);
    const folders = [['photos', 'Photos', 'Images only'], ['documents', 'Documents', 'PDFs and documents only · up to 10 MB'], ['videos', 'Videos', 'Videos only'], ['logo', 'Logo', 'Images only · one file']];
    for (const [key, name, hint] of folders) {
      $$('[data-hl]', step).forEach((line) => line.classList.toggle('on', line.dataset.hl === key));
      tiles.insertAdjacentHTML('beforeend', `<div class="tile in"><div class="art" style="background:var(--yellow)"><span class="ico folder" style="background:var(--white)"></span></div><b>${name}</b><small>${hint}</small></div>`);
      await c.wait(1100);
    }
    $$('[data-hl]', step).forEach((line) => line.classList.remove('on'));
    c.caption('Every contact has these four folders');
  },

  async model(c) {
    c.url('crm.test/cabinet');
    const s = c.scene('<div class="tree2" data-tree></div>');
    const tree = $('[data-tree]', s);
    const add = (html, depth) => {
      tree.insertAdjacentHTML('beforeend', `<div class="n in" style="--d:${depth}">${html}</div>`);
    };
    add('<b>contacts</b><code>Contact::BASE</code>', 0);
    for (const [name, key] of [['Acme Corp', 1], ['Globex', 2], ['Vandelay Industries', 3]]) {
      await c.wait(700);
      add(`<b>${name}</b><code>contacts/${key}</code>`, 1);
      await c.wait(300);
      add(`${TABS.map((t) => `<span class="badge fixed">${t}</span>`).join(' ')}`, 2);
    }
    c.caption('A new contact has its folders at once');
  },

  async sizes(c) {
    await BUILD.sizes(c);
  },

  async provider(c) {
    c.url('crm.test · requests');
    const s = c.scene('<div class="log" data-log></div>');
    const log = $('[data-log]', s);
    const requests = [
      ['Ann · staff', 'uploads storefront.jpg to contacts/1/photos', '201', 'yes'],
      ['Ann · staff', 'adds a YouTube link to contacts/1/videos', '201', 'yes'],
      ['Nina · Globex', 'opens contacts/2/documents', '200', 'yes'],
      ['Nina · Globex', 'opens contacts/1/photos', '403', 'no'],
      ['Nina · Globex', 'deletes an entry in contacts/2/photos', '403', 'no'],
      ['Guest', 'opens contacts/2', '403', 'no'],
    ];
    for (const [who, what, code, kind] of requests) {
      log.insertAdjacentHTML('beforeend', `<div class="req in"><b>${who}</b><small>${what}</small><span class="st ${kind}">${code}</span></div>`);
      await c.wait(900);
    }
    c.caption('Your function decides each request');
  },

  async browser(c) {
    c.url('crm.test/contacts/1');
    c.scene('<div class="shot-scene"><img class="in" src="/assets/shots/file-browser.jpg" width="900" height="602" alt="The file browser in the folder Photos of Acme Corp, with a folder, three photos and the details of Storefront.jpg."></div>');
    await c.wait(600);
    c.caption('The real FileBrowser component');
  },

  async references(c) {
    c.url('crm.test/listings/12');
    const s = c.scene(`<div class="crm-head"><span class="avatar">${LOGO_NEW}</span><div><b>12 Main Street</b><small>Listing 12</small></div></div>
      <div class="field"><label>Cover</label><div class="input" data-cover></div></div>
      <div class="field"><label>Gallery</label><div class="input" data-gallery></div></div>
      <div class="field"><label>Used in · storefront.jpg</label><div class="rows" data-used></div></div>`);
    await c.wait(500);
    $('[data-cover]', s).innerHTML = '<span class="picked in">storefront.jpg</span>';
    await c.wait(700);
    for (const name of ['office.jpg', 'team-day.jpg', 'storefront.jpg']) {
      $('[data-gallery]', s).insertAdjacentHTML('beforeend', `<span class="picked in">${name}</span>`);
      await c.wait(450);
    }
    await c.wait(400);
    for (const [title, role] of [['Listing 12 · 12 Main Street', 'cover'], ['Listing 12 · 12 Main Street', 'gallery']]) {
      $('[data-used]', s).insertAdjacentHTML('beforeend', row(title, `as ${role}`, '<span class="ico" style="width:36px;height:36px;font-size:14px;border-width:2px">↗</span>', 'in'));
      await c.wait(600);
    }
    c.caption('The file stays in contacts/1/photos');
  },

  async form(c) {
    c.url('crm.test/listings/12/edit');
    c.scene('<div class="shot-scene"><img class="in" src="/assets/shots/file-input.jpg" width="480" height="184" alt="The form field Photos with two chosen photos as cards, and the button Choose files." style="width:70%"><img class="in second" src="/assets/shots/file-picker.jpg" width="960" height="650" alt="The file picker dialog with two selected photos." style="animation-delay:.5s"></div>');
    await c.wait(800);
    c.caption('FileInput, and the FilePicker that it opens');
  },

  async remote(c) {
    c.url('crm.test/connections/marketing');
    const items = [['Listings', 'folder'], ['Brand', 'folder'], ['front.jpg', 'image · 3.1 MB'], ['floor-plan.pdf', 'pdf · 0.6 MB']];
    const s = c.scene(`<div class="crm-head"><span class="avatar" style="background:var(--blue)"><b style="font:700 15px var(--mono)">SP</b></span><div><b>Marketing</b><small>SharePoint · connections/marketing</small></div></div>
      <div class="area" data-area><div class="rows">${items.map(([n, k]) => row(n, k, k === 'folder' ? '<span class="ico folder" style="margin-left:4px"></span>' : k.startsWith('pdf') ? PDF : `<span class="ico" style="overflow:hidden;position:relative">${P.front}</span>`)).join('')}</div></div>`);
    const front = $$('.row', s)[2];
    await c.wait(500);
    await c.click(front);
    $('span:last-child', front).outerHTML = '<span class="state wait">copying</span>';
    c.caption('Picked: cabinet copies the file once');
    await c.wait(1600);
    $('.state', front).outerHTML = '<span class="state">ready</span>';
    c.caption('Pages now load the copy, not SharePoint');
  },
};

// ---------------------------------------------------------------------------------------------
// Scroll: the step at the middle of the screen plays its scene.
function scrollies() {
  const all = [];
  for (const root of $$('[data-scrolly]')) {
    const scenes = root.dataset.scrolly === 'code' ? CODE : BUILD;
    const screen = $('.screen', root);
    const steps = $$('[data-step]', root);
    const stage = player(screen);
    let current = null;
    const activate = (step) => {
      if (step === current) return;
      current = step;
      steps.forEach((s) => s.classList.toggle('on', s === step));
      const scene = scenes[step.dataset.step];
      if (scene) stage.play((c) => scene(c, step));
    };
    stage.replay.addEventListener('click', () => {
      const step = current;
      current = null;
      activate(step);
    });
    all.push({ root, steps, activate, stage });
  }
  const update = () => {
    const narrow = innerWidth <= 860;
    const line = innerHeight * (narrow ? 0.76 : 0.5);
    for (const s of all) {
      const box = s.root.getBoundingClientRect();
      if (box.bottom < 0 || box.top > innerHeight) {
        s.stage.stop();
        continue;
      }
      let best = s.steps[0];
      let distance = Infinity;
      for (const step of s.steps) {
        const card = step.firstElementChild.getBoundingClientRect();
        const d = Math.abs(card.top + card.height / 2 - line);
        if (d < distance) {
          distance = d;
          best = step;
        }
      }
      s.activate(best);
    }
  };
  return update;
}

// ---------------------------------------------------------------------------------------------
// The cover: files drop into the folders of a drawer. The logo folder holds one file.
function drawer() {
  const root = $('[data-drawer]');
  if (!root || reducedMotion) return;
  const folders = $$('.dfolder', root);
  const drops = [
    [0, 'office.jpg', 'image · 2.1 MB'],
    [1, 'offer.pdf', 'pdf · 1.1 MB'],
    [2, 'youtu.be/aqz-KE-bpKQ', 'video · YouTube'],
    [3, 'logo-2026.png', 'replaces the old logo'],
    [0, 'storefront.jpg', 'image · 2.4 MB'],
    [1, 'contract.pdf', 'pdf · 0.8 MB'],
  ];
  let visible = false;
  let i = 0;
  new IntersectionObserver(([entry]) => (visible = entry.isIntersecting)).observe(root);
  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  (async () => {
    for (;;) {
      await wait(1500);
      if (!visible || document.hidden) continue;
      const [index, name, sub] = drops[i % drops.length];
      i += 1;
      const folder = folders[index];
      const paper = document.createElement('div');
      paper.className = 'paper';
      paper.style.setProperty('--x', getComputedStyle($('.tab', folder)).left);
      paper.innerHTML = `${escape(name)}<small>${escape(sub)}</small>`;
      const old = index === 3 ? $('.paper', folder) : null;
      folder.append(paper);
      await frame();
      folder.classList.add('lift');
      paper.classList.add('in');
      if (old) old.classList.add('out');
      await wait(700);
      folder.classList.remove('lift');
      await wait(400);
      if (old) old.remove();
      const papers = $$('.paper', folder);
      if (papers.length > 2) papers[0].remove();
    }
  })();
}

// ---------------------------------------------------------------------------------------------
// The language of the code examples: Rust or PHP, the same on every page.
function languages() {
  const buttons = $$('[data-set-lang]');
  const set = (lang, remember = true) => {
    document.documentElement.dataset.lang = lang;
    buttons.forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.setLang === lang)));
    if (remember) store.set('cabinet-lang', lang);
  };
  for (const button of buttons) button.addEventListener('click', () => set(button.dataset.setLang));
  set(document.documentElement.dataset.lang || 'php', false);
}

// ---------------------------------------------------------------------------------------------
// The presenter bar: where you are, and the next and previous slide. The keys ← and → move too.
function deckbar(update) {
  const bar = $('[data-deckbar]');
  const progress = $('[data-progress]');
  const slides = $$('[data-slide]');
  if (!bar || slides.length === 0) return () => {};
  const label = $('[data-where-label]', bar);
  const part = $('[data-where-part]', bar);
  const prev = $('[data-prev]', bar);
  const next = $('[data-next]', bar);
  const line = () => innerHeight * (innerWidth <= 860 ? 0.76 : 0.5);
  // A step counts from its card; a slide from its top.
  const anchor = (slide) => {
    if (!slide.matches('[data-step]')) return slide.getBoundingClientRect().top;
    const card = slide.firstElementChild.getBoundingClientRect();
    return card.top + card.height / 2 - line() + innerHeight * 0.1;
  };
  const index = () => {
    let found = 0;
    slides.forEach((slide, i) => {
      if (anchor(slide) <= innerHeight * 0.3) found = i;
    });
    return found;
  };
  const go = (i) => {
    const slide = slides[Math.max(0, Math.min(slides.length - 1, i))];
    let target = slide.getBoundingClientRect().top + scrollY;
    if (slide.matches('[data-step]')) {
      const card = slide.firstElementChild.getBoundingClientRect();
      target = card.top + card.height / 2 + scrollY - line();
    }
    scrollTo({ top: Math.max(0, target), behavior: reducedMotion ? 'auto' : 'smooth' });
  };
  prev.addEventListener('click', () => go(index() - 1));
  next.addEventListener('click', () => go(index() + 1));
  addEventListener('keydown', (event) => {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    if (event.target.closest('input, textarea, select, [contenteditable]')) return;
    if (event.key === 'ArrowRight' || event.key === 'j') {
      event.preventDefault();
      go(index() + 1);
    } else if (event.key === 'ArrowLeft' || event.key === 'k') {
      event.preventDefault();
      go(index() - 1);
    }
  });
  return () => {
    const i = index();
    const slide = slides[i];
    label.textContent = slide.dataset.label || '';
    part.textContent = `${slide.closest('[data-part]')?.dataset.part ?? 'Start'} · ${i + 1} of ${slides.length}`;
    prev.disabled = i === 0;
    next.disabled = i === slides.length - 1;
    bar.classList.toggle('on', scrollY > innerHeight * 0.5);
    const max = document.documentElement.scrollHeight - innerHeight;
    progress.style.width = `${max > 0 ? (scrollY / max) * 100 : 0}%`;
    update();
  };
}

// ---------------------------------------------------------------------------------------------
// Part titles come in when they are on screen.
function parts() {
  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (entry.isIntersecting) entry.target.classList.add('in');
    }
  }, { threshold: 0.3 });
  $$('.part').forEach((part) => observer.observe(part));
}

// ---------------------------------------------------------------------------------------------
// Part 3: the rules. Drag a file onto a folder, or select a file, then a folder.
function rulesGame() {
  const root = $('[data-game]');
  if (!root) return;
  const answer = $('[data-answer]', root);
  const folders = {
    photos: { label: 'Photos', accepts: ['image'] },
    documents: { label: 'Documents', accepts: ['pdf', 'document'], max: 10 },
    videos: { label: 'Videos', accepts: ['video'], sources: ['disk', 'youtube', 'vimeo'] },
    logo: { label: 'Logo', accepts: ['image'], single: true },
  };
  const files = {
    storefront: { name: 'storefront.jpg', kind: 'image', source: 'disk', size: 2.4 },
    offer: { name: 'offer.pdf', kind: 'pdf', source: 'disk', size: 1.1 },
    scan: { name: 'scan.pdf', kind: 'pdf', source: 'disk', size: 14.2 },
    tour: { name: 'tour.mp4', kind: 'video', source: 'disk', size: 38 },
    youtube: { name: 'https://youtu.be/aqz-KE-bpKQ', kind: 'video', source: 'youtube' },
    spotify: { name: 'spotify:track:4uLU6hMCjMI75M1A2tKUQC', kind: 'audio', source: 'link' },
  };
  const check = (file, folder) => {
    if (!folder.accepts.includes(file.kind)) return `this folder accepts ${folder.accepts.join(', ')}, not ${file.kind}`;
    if (folder.sources && !folder.sources.includes(file.source)) return `this folder accepts entries from ${folder.sources.join(', ')}, not from ${file.source}`;
    if (folder.max && file.size > folder.max) return `this folder accepts files of up to ${folder.max.toFixed(1)} MB, and this file has ${file.size.toFixed(1)} MB`;
    return null;
  };
  const cards = $$('[data-file]', root);
  const bins = $$('[data-bin]', root);
  let selected = null;

  const drop = (fileKey, binKey) => {
    const file = files[fileKey];
    const folder = folders[binKey];
    const refused = check(file, folder);
    const swap = !refused && folder.single;
    bins.forEach((bin) => bin.classList.remove('yes', 'no', 'swap'));
    const bin = bins.find((b) => b.dataset.bin === binKey);
    bin.classList.add(refused ? 'no' : swap ? 'swap' : 'yes');
    const status = refused ? '<span class="st no">422</span>' : '<span class="st yes">201</span>';
    const route = file.source === 'disk' ? 'POST /cabinet/entries' : 'POST /cabinet/links';
    const message = refused ?? (swap ? 'added to Logo. The old logo is deleted, and "replaced" gives its ID.' : `added to ${folder.label}`);
    answer.innerHTML = `<div class="top">${status}<span>${route} · ${escape(file.name)} → contacts/1/${binKey}</span></div><div class="msg">${escape(message)}</div>`;
    answer.classList.remove('in');
    void answer.offsetWidth;
    answer.classList.add('in');
  };
  const select = (card) => {
    selected = card;
    cards.forEach((c) => c.setAttribute('aria-pressed', String(c === card)));
  };
  for (const card of cards) {
    card.addEventListener('click', () => select(card));
    card.addEventListener('pointerdown', (event) => {
      if (event.button !== 0) return;
      const start = [event.clientX, event.clientY];
      let ghost = null;
      const move = (e) => {
        if (!ghost && Math.hypot(e.clientX - start[0], e.clientY - start[1]) < 6) return;
        if (!ghost) {
          ghost = card.cloneNode(true);
          ghost.classList.add('ghost');
          document.body.append(ghost);
          select(card);
        }
        ghost.style.left = `${e.clientX - 40}px`;
        ghost.style.top = `${e.clientY - 20}px`;
        const over = document.elementFromPoint(e.clientX, e.clientY)?.closest('[data-bin]');
        bins.forEach((b) => b.classList.toggle('over', b === over));
      };
      const up = (e) => {
        removeEventListener('pointermove', move);
        removeEventListener('pointerup', up);
        if (!ghost) return;
        ghost.remove();
        bins.forEach((b) => b.classList.remove('over'));
        const over = document.elementFromPoint(e.clientX, e.clientY)?.closest('[data-bin]');
        if (over) drop(card.dataset.file, over.dataset.bin);
      };
      addEventListener('pointermove', move);
      addEventListener('pointerup', up);
    });
  }
  for (const bin of bins) {
    bin.addEventListener('click', () => {
      if (selected) drop(selected.dataset.file, bin.dataset.bin);
    });
  }
  select(cards[2]);
  drop('scan', 'documents');
}

// ---------------------------------------------------------------------------------------------
// Part 3: who makes the image sizes.
function makers() {
  const root = $('[data-makers]');
  if (!root) return;
  const buttons = $$('[data-maker]', root);
  const out = $('[data-maker-out]', root);
  const data = {
    native: {
      url: '/cabinet/entries/01jf8q…/variants/<span class="hl">thumb</span>',
      who: 'Your app, on the first request for the size. The command <code>cabinet:variants</code> makes them before.',
      store: '<code>cabinet/01jf8q…/thumb.webp</code>, next to the original.',
    },
    imgproxy: {
      url: 'https://img.acme.test/kW3x…/<span class="hl">rs:fill:320:320</span>/aHR0cHM6Ly9hY21l….<span class="hl">webp</span>',
      who: 'Your imgproxy server, when the browser loads the URL. Cabinet signs the URL with your key and salt.',
      store: 'Nothing on your disk. imgproxy must be able to load the original.',
    },
    cloudflare: {
      url: 'https://acme.test/cdn-cgi/image/<span class="hl">width=320,height=320,fit=cover,format=webp</span>/https://acme.test/storage/cabinet/01jf8q…/original.jpg',
      who: 'Cloudflare Images, when the browser loads the URL.',
      store: 'Nothing on your disk. Cloudflare must be able to load the original.',
    },
  };
  for (const button of buttons) {
    button.addEventListener('click', () => {
      const d = data[button.dataset.maker];
      buttons.forEach((b) => b.setAttribute('aria-pressed', String(b === button)));
      $('[data-maker-url]', out).innerHTML = d.url;
      $('[data-maker-who]', out).innerHTML = d.who;
      $('[data-maker-store]', out).innerHTML = d.store;
    });
  }
}

for (const code of $$(':not(pre) > code')) {
  if (code.textContent.length <= 24) code.classList.add('short');
}
languages();
drawer();
parts();
rulesGame();
makers();
const tick = deckbar(scrollies());
let queued = false;
addEventListener('scroll', () => {
  if (!queued) requestAnimationFrame(() => {
    queued = false;
    tick();
  });
  queued = true;
}, { passive: true });
addEventListener('resize', tick);
tick();
