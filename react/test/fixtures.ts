import { vi } from 'vitest';
import type { CabinetClient } from '../src/client';
import type { ConnectionData, EntryData, Listing, RemoteItemData } from '../src/types';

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
    sync: null,
    extra: {},
    ...overrides,
  };
}

export function remote(overrides: Partial<RemoteItemData> = {}): RemoteItemData {
  return {
    id: 'DRIVEITEM1',
    parent: 'DRIVEROOT',
    name: 'front.jpg',
    folder: false,
    kind: 'image',
    mime: 'image/jpeg',
    size: 2516582,
    version: 'c:1',
    modified: '2026-12-10T09:00:00Z',
    web_url: 'https://acme.sharepoint.example/front.jpg',
    connection: '01JCONN0000000000000000001',
    thumbnail_url: '/cabinet/connections/01JCONN0000000000000000001/thumbnails/DRIVEITEM1',
    entry_id: null,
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
    remote: [],
    cursor: null,
    actions: [],
    ...overrides,
  };
}

/** The mount `connections/marketing` with one used file and one remote file. */
export function mountListing(overrides: Partial<Listing> = {}): Listing {
  const path = 'connections/marketing';
  return listing({
    folder: { path, name: 'marketing', label: 'Marketing', kind: 'mount', editable: false },
    breadcrumbs: [
      { path: '', label: 'Files' },
      { path: 'connections', label: 'Connections' },
      { path, label: 'Marketing' },
    ],
    folders: [{ path: `${path}/Brand`, name: 'Brand', label: 'Brand', kind: 'mount', editable: false }],
    entries: [
      entry({
        id: 'USED1',
        folder: path,
        name: 'banner.png',
        source: 'graph',
        sync: { state: 'pending', connection: '01JCONN0000000000000000001', synced_at: null, version: 'c:1' },
      }),
    ],
    remote: [remote({ id: 'ITEM-USED', name: 'banner.png', entry_id: 'USED1' }), remote()],
    rules: { accepts: [], sources: [], max_bytes: null, single: false, variants: [] },
    ...overrides,
  });
}

export function connection(overrides: Partial<ConnectionData> = {}): ConnectionData {
  return {
    id: '01JCONN0000000000000000001',
    connector: 'graph',
    name: 'Marketing',
    mount: 'connections/marketing',
    state: 'active',
    error: null,
    synced_at: '2026-12-10T09:00:00Z',
    policy: { on_change: 'update', on_delete: 'keep' },
    rules: null,
    capabilities: ['thumbnails', 'changes', 'feeds', 'oauth'],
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
    addRemote: vi.fn(async (_connection: string, item: string, folder?: string) => ({
      entry: entry({ id: `entry-${item}`, folder: folder ?? '', source: 'graph' }),
      replaced: [],
    })),
    entry: vi.fn(async (id: string) => ({ entry: entry({ id }), references: [] })),
    updateEntry: vi.fn(),
    duplicateEntry: vi.fn(async (id: string, folder?: string) => entry({ id: `${id}-copy`, folder: folder ?? '' })),
    deleteEntry: vi.fn(),
    runAction: vi.fn(async () => ({ message: null, refresh: false, download_url: null, redirect_url: null, entries: [] })),
    connections: vi.fn(async () => [connection()]),
    createConnection: vi.fn(async () => connection()),
    updateConnection: vi.fn(async () => connection()),
    deleteConnection: vi.fn(async () => undefined),
    syncConnection: vi.fn(async () => undefined),
    connectUrl: (connector, name, mount) => `/cabinet/connections/connect/${connector}?name=${encodeURIComponent(name)}&mount=${encodeURIComponent(mount)}`,
    thumbnailUrl: (id, item) => `/cabinet/connections/${id}/thumbnails/${item}`,
  };
}
