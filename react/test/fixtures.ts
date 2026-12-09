import { vi } from 'vitest';
import type { CabinetClient } from '../src/client';
import type { EntryData, Listing } from '../src/types';

export function entry(overrides: Partial<EntryData> = {}): EntryData {
  return {
    id: '01JACME0000000000000000001',
    folder: 'crm/contacts/42',
    name: 'logo.png',
    kind: 'image',
    source: 'disk',
    size: 20480,
    mime: 'image/png',
    url: '/cabinet/entries/01JACME0000000000000000001/content',
    download_url: '/cabinet/entries/01JACME0000000000000000001/download',
    variants: { thumb: '/cabinet/entries/01JACME0000000000000000001/variants/thumb' },
    preview: { type: 'image', url: '/cabinet/entries/01JACME0000000000000000001/content' },
    info: { title: null, author: null, thumbnail: null, duration: null, url: null },
    position: 0,
    created_at: '2026-12-01T10:00:00Z',
    ...overrides,
  };
}

export function listing(overrides: Partial<Listing> = {}): Listing {
  return {
    folder: { path: 'crm/contacts/42', name: '42', label: 'Acme Corp', kind: 'model', editable: false },
    breadcrumbs: [
      { path: '', label: 'Files' },
      { path: 'crm', label: 'CRM' },
      { path: 'crm/contacts', label: 'Contacts' },
      { path: 'crm/contacts/42', label: 'Acme Corp' },
    ],
    folders: [
      { path: 'crm/contacts/42/logos', name: 'logos', label: 'Logos', kind: 'fixed', editable: false },
      { path: 'crm/contacts/42/drafts', name: 'drafts', label: 'drafts', kind: 'dynamic', editable: true },
    ],
    entries: [entry()],
    rules: { accepts: ['image'], sources: [], max_bytes: 5 * 1024 * 1024, single: true, variants: ['thumb'] },
    ...overrides,
  };
}

export function fakeClient(list: (path: string) => Listing): CabinetClient {
  return {
    list: vi.fn(async (path: string) => list(path)),
    createFolder: vi.fn(),
    renameFolder: vi.fn(),
    moveFolder: vi.fn(),
    deleteFolder: vi.fn(),
    upload: vi.fn(),
    addLink: vi.fn(),
    entry: vi.fn(async (id: string) => ({ entry: entry({ id }), usages: [] })),
    updateEntry: vi.fn(),
    copyEntry: vi.fn(),
    deleteEntry: vi.fn(),
  };
}
