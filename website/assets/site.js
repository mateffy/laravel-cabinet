// The reference: the menu marks the article you read, and shows how far you have read.
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)').matches;
const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];

// Short inline code stays on one line.
for (const code of $$(':not(pre) > code')) {
  if (code.textContent.length <= 24) code.classList.add('short');
}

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

referenceMenu();

// The language of the code examples: PHP or Rust, the same on every page.
function languages() {
  const buttons = $$('[data-set-lang]');
  if (buttons.length === 0) return;
  const set = (lang, remember = true) => {
    document.documentElement.dataset.lang = lang;
    buttons.forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.setLang === lang)));
    if (remember) {
      try { localStorage.setItem('cabinet-lang', lang); } catch { /* private mode */ }
    }
  };
  for (const button of buttons) button.addEventListener('click', () => set(button.dataset.setLang));
  set(document.documentElement.dataset.lang || 'php', false);
}

languages();
