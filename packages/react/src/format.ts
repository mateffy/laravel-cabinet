import type { EntryData, Kind, Rules } from './types';

/** The IDs of entries, such as for a form field. */
export function ids(entries: readonly EntryData[]): string[] {
  return entries.map((entry) => entry.id);
}

export function humanSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let size = bytes / 1024;
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024;
    unit += 1;
  }
  return `${size >= 10 || Number.isInteger(size) ? Math.round(size) : size.toFixed(1)} ${units[unit]}`;
}

const plurals: Record<Kind, string> = {
  image: 'images',
  video: 'videos',
  audio: 'audio',
  pdf: 'PDFs',
  document: 'documents',
  spreadsheet: 'spreadsheets',
  presentation: 'presentations',
  archive: 'archives',
  text: 'text files',
  link: 'links',
  record: 'records',
  other: 'other files',
};

/** A short summary of a folder's rules, such as "Images only · up to 5 MB · one file". */
export function rulesHint(rules: Rules): string {
  const parts: string[] = [];
  if (rules.accepts.length > 0) {
    parts.push(capitalize(`${list(rules.accepts.map((kind) => plurals[kind]))} only`));
  }
  if (rules.max_bytes !== null) parts.push(`up to ${humanSize(rules.max_bytes)}`);
  if (rules.single) parts.push('one file');
  return parts.join(' · ');
}

const patterns: Partial<Record<Kind, string>> = {
  image: 'image/*',
  video: 'video/*',
  audio: 'audio/*',
  pdf: 'application/pdf,.pdf',
  document: '.doc,.docx,.odt,.rtf,.pages',
  spreadsheet: '.xls,.xlsx,.ods,.csv,.tsv,.numbers',
  presentation: '.ppt,.pptx,.odp,.key',
  archive: '.zip,.tar,.gz,.tgz,.7z,.rar',
  text: 'text/*,.md,.json,.xml,.yaml,.yml,.toml',
};

/** The `accept` attribute for a file input, or `undefined` when any file may do. */
export function acceptAttribute(accepts: readonly Kind[]): string | undefined {
  if (accepts.length === 0 || accepts.includes('other')) return undefined;
  const found = accepts.flatMap((kind) => patterns[kind] ?? []);
  return found.length > 0 ? found.join(',') : undefined;
}

export function acceptsUploads(rules: Rules): boolean {
  const kinds = rules.accepts.length === 0 || rules.accepts.some((kind) => kind !== 'link' && kind !== 'record');
  return kinds && (rules.sources.length === 0 || rules.sources.includes('disk'));
}

export function acceptsLinks(rules: Rules): boolean {
  return rules.sources.length === 0 || rules.sources.some((source) => source !== 'disk');
}

/**
 * The image to show on a tile: the named variant, else the first variant, else the image itself,
 * else the source's thumbnail.
 */
export function thumbnailOf(entry: EntryData, variant?: string): string | null {
  if (variant && entry.variants[variant]) return entry.variants[variant];
  const first = Object.values(entry.variants)[0];
  if (first) return first;
  if (entry.preview.type === 'image') return entry.preview.url;
  return entry.info.thumbnail;
}

export function isPlayable(entry: EntryData): boolean {
  return entry.kind === 'video' || (entry.preview.type === 'embed' && entry.kind !== 'audio');
}

/** `url`, unless its scheme could run script in the page. */
export function safeHref(url: string): string | undefined {
  return /^\s*(javascript|data|vbscript):/i.test(url) ? undefined : url;
}

export function formatDate(iso: string): string {
  const date = new Date(iso);
  return Number.isNaN(date.getTime()) ? iso : date.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
}

function list(items: string[]): string {
  if (items.length <= 1) return items.join('');
  if (items.length === 2) return `${items[0]} and ${items[1]}`;
  return `${items.slice(0, -1).join(', ')}, and ${items[items.length - 1]}`;
}

function capitalize(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}
