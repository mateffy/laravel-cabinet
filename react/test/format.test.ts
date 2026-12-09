import { describe, expect, it } from 'vitest';
import { acceptAttribute, acceptsLinks, acceptsUploads, formatDate, humanSize, ids, isPlayable, rulesHint, safeHref, thumbnailOf } from '../src/format';
import type { Rules } from '../src/types';
import { entry } from './fixtures';

const rules = (overrides: Partial<Rules> = {}): Rules => ({ accepts: [], sources: [], max_bytes: null, single: false, variants: [], ...overrides });

describe('humanSize', () => {
  it('shows bytes, kilobytes, and megabytes', () => {
    expect(humanSize(0)).toBe('0 B');
    expect(humanSize(512)).toBe('512 B');
    expect(humanSize(1024)).toBe('1 KB');
    expect(humanSize(1536)).toBe('1.5 KB');
    expect(humanSize(20480)).toBe('20 KB');
    expect(humanSize(5 * 1024 * 1024)).toBe('5 MB');
  });

  it('rounds large values and stops at terabytes', () => {
    expect(humanSize(1234567890)).toBe('1.1 GB');
    expect(humanSize(1024 ** 5)).toBe('1024 TB');
  });
});

describe('rulesHint', () => {
  it('names two kinds, a size, and a single file', () => {
    expect(rulesHint(rules({ accepts: ['image', 'pdf'], max_bytes: 5 * 1024 * 1024, single: true }))).toBe('Images and PDFs only · up to 5 MB · one file');
  });

  it('joins three kinds with a comma and "and"', () => {
    expect(rulesHint(rules({ accepts: ['image', 'video', 'pdf'] }))).toBe('Images, videos, and PDFs only');
    expect(rulesHint(rules({ accepts: ['other'] }))).toBe('Other files only');
  });

  it('is empty without rules', () => {
    expect(rulesHint(rules())).toBe('');
  });
});

describe('acceptAttribute', () => {
  it('lists the patterns of the accepted kinds', () => {
    expect(acceptAttribute(['image', 'pdf'])).toBe('image/*,application/pdf,.pdf');
  });

  it('is undefined when anything may do', () => {
    expect(acceptAttribute([])).toBeUndefined();
    expect(acceptAttribute(['other'])).toBeUndefined();
    expect(acceptAttribute(['record'])).toBeUndefined();
  });
});

describe('acceptsUploads and acceptsLinks', () => {
  it('follows the kinds and the sources', () => {
    expect(acceptsUploads(rules())).toBe(true);
    expect(acceptsUploads(rules({ accepts: ['image'] }))).toBe(true);
    expect(acceptsUploads(rules({ accepts: ['link'] }))).toBe(false);
    expect(acceptsUploads(rules({ accepts: ['record'] }))).toBe(false);
    expect(acceptsUploads(rules({ accepts: ['link', 'image'] }))).toBe(true);
    expect(acceptsUploads(rules({ sources: ['graph'] }))).toBe(false);
    expect(acceptsUploads(rules({ sources: ['disk', 'graph'] }))).toBe(true);
  });

  it('allows links unless the folder is disk-only', () => {
    expect(acceptsLinks(rules())).toBe(true);
    expect(acceptsLinks(rules({ sources: ['graph'] }))).toBe(true);
    expect(acceptsLinks(rules({ sources: ['disk', 'graph'] }))).toBe(true);
    expect(acceptsLinks(rules({ sources: ['disk'] }))).toBe(false);
  });
});

describe('thumbnailOf', () => {
  it('prefers the named variant, then the first, then the image, then the source thumbnail', () => {
    const withVariants = entry({ variants: { thumb: '/thumb.png', card: '/card.png' } });
    expect(thumbnailOf(withVariants, 'card')).toBe('/card.png');
    expect(thumbnailOf(withVariants, 'missing')).toBe('/thumb.png');
    expect(thumbnailOf(entry({ variants: {}, preview: { type: 'image', url: '/content.png' } }))).toBe('/content.png');
    expect(thumbnailOf(entry({ variants: {}, preview: { type: 'none' }, info: { title: null, author: null, thumbnail: '/source.jpg', duration: null, url: null } }))).toBe('/source.jpg');
    expect(thumbnailOf(entry({ variants: {}, preview: { type: 'none' } }))).toBeNull();
  });
});

describe('isPlayable', () => {
  it('is true for videos and embeds that are not audio', () => {
    expect(isPlayable(entry({ kind: 'video' }))).toBe(true);
    expect(isPlayable(entry({ kind: 'video', preview: { type: 'embed', url: 'https://x/embed', aspect: null } }))).toBe(true);
    expect(isPlayable(entry({ kind: 'audio', preview: { type: 'embed', url: 'https://x/embed', aspect: null } }))).toBe(false);
    expect(isPlayable(entry())).toBe(false);
  });
});

describe('safeHref', () => {
  it('keeps safe URLs and drops script schemes', () => {
    expect(safeHref('https://acme.example/f.pdf')).toBe('https://acme.example/f.pdf');
    expect(safeHref('/listings/7')).toBe('/listings/7');
    expect(safeHref('javascript:alert(1)')).toBeUndefined();
    expect(safeHref('  JaVaScRiPt:alert(1)')).toBeUndefined();
    expect(safeHref('data:text/html,<script>')).toBeUndefined();
    expect(safeHref('vbscript:msgbox')).toBeUndefined();
  });
});

describe('formatDate, ids, and humanSize', () => {
  it('formats dates and keeps a date the browser cannot read', () => {
    expect(formatDate('2026-12-01T10:00:00Z')).toMatch(/2026/);
    expect(formatDate('not a date')).toBe('not a date');
  });

  it('gives the IDs of entries', () => {
    expect(ids([entry({ id: 'a' }), entry({ id: 'b' })])).toEqual(['a', 'b']);
  });
});
