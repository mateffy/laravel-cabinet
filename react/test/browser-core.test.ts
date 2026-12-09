import { afterEach, describe, expect, it, vi } from 'vitest';
import { applyResult, browserOperations } from '../src/browser/actions';
import { appendPage, entryItem, folderItem, isEditable, isReadOnlyFolder, itemName, isWithin, listingItems, remoteItem } from '../src/browser/items';
import { menuFor, type MenuEnv, serverActionsFor } from '../src/browser/menu';
import type { ClientAction } from '../src/customize';
import { defaultLabels } from '../src/labels';
import type { ActionInfo, Listing } from '../src/types';
import { entry, fakeClient, listing, remote } from './fixtures';

afterEach(() => vi.restoreAllMocks());

const folder = { path: 'crm/contacts/42/logos', name: 'logos', label: 'Logos', kind: 'fixed' as const, editable: false };

describe('items', () => {
  it('takes remote folders of the mount and hides the remote files that have an entry', () => {
    const base = listing({
      entries: [entry({ id: 'USED1', name: 'banner.png' })],
      folders: [folder],
      remote: [
        remote({ id: 'FOLDER1', name: 'Brand', folder: true }),
        remote({ id: 'FOLDER2', name: 'logos', folder: true }),
        remote({ id: 'ITEM-USED', entry_id: 'USED1' }),
        remote({ id: 'ITEM-NEW' }),
      ],
    });
    const items = listingItems(base);

    expect(items.map(itemName)).toEqual(['Logos', 'Brand', 'banner.png', 'front.jpg']);
    expect(items[1]).toMatchObject({ type: 'folder', folder: { path: 'crm/contacts/42/Brand', kind: 'mount' } });
    expect(items[3]).toMatchObject({ type: 'remote', key: 'remote:01JCONN0000000000000000001:ITEM-NEW' });
  });

  it('makes the path of a remote folder of the root', () => {
    const root = listing({ folder: { path: '', name: '', label: 'Files', kind: 'structure', editable: false }, folders: [], entries: [], remote: [remote({ name: 'Brand', folder: true })] });
    expect(listingItems(root)[0]).toMatchObject({ type: 'folder', folder: { path: 'Brand', name: 'Brand' } });
  });

  it('names the items and decides what may be edited or must be read-only', () => {
    expect(itemName(folderItem(folder))).toBe('Logos');
    expect(itemName(remoteItem(remote(), ''))).toBe('front.jpg');

    expect(isEditable(entryItem(entry()))).toBe(true);
    expect(isEditable(folderItem(folder))).toBe(false);
    expect(isEditable(folderItem({ ...folder, editable: true }))).toBe(true);
    expect(isEditable(remoteItem(remote(), ''))).toBe(false);

    expect(isReadOnlyFolder({ ...folder, kind: 'mount' })).toBe(true);
    expect(isReadOnlyFolder({ ...folder, kind: 'feed' })).toBe(true);
    expect(isReadOnlyFolder(folder)).toBe(false);
    expect(isReadOnlyFolder(null)).toBe(false);
    expect(isReadOnlyFolder(undefined)).toBe(false);

    expect(isWithin('a/b', '')).toBe(true);
    expect(isWithin('a/b', 'a/b')).toBe(true);
    expect(isWithin('a/b/c', 'a/b')).toBe(true);
    expect(isWithin('a/bc', 'a/b')).toBe(false);
  });

  it('takes a listing without remote files from an older server', () => {
    const bare = { ...listing(), remote: undefined } as unknown as Listing;
    expect(listingItems(bare).map(itemName)).toEqual(['Logos', 'drafts', 'logo.png']);
  });

  it('merges a page without the items it already has', () => {
    const first = listing({ entries: [entry({ id: 'a' })], remote: [remote({ id: 'x' })] });
    const second = listing({
      entries: [entry({ id: 'a' }), entry({ id: 'b' })],
      folders: [folder, ...first.folders],
      remote: [remote({ id: 'x' }), remote({ id: 'y' })],
      cursor: 'next',
    });
    const merged: Listing = appendPage(first, second);

    expect(merged.entries.map((item) => item.id)).toEqual(['a', 'b']);
    expect(merged.remote.map((item) => item.id)).toEqual(['x', 'y']);
    expect(merged.cursor).toBe('next');
  });
});

describe('menuFor', () => {
  const act = (name: string, overrides: Partial<ActionInfo> = {}): ActionInfo => ({
    name,
    label: name,
    icon: null,
    kinds: [],
    sources: [],
    many: true,
    confirm: null,
    danger: false,
    input: [],
    ...overrides,
  });

  function menuEnv(overrides: Partial<MenuEnv> = {}): MenuEnv {
    return {
      labels: defaultLabels,
      hidden: [],
      serverActions: [],
      clientActions: [],
      context: (entries) => ({ entries, folder: null, client: fakeClient(() => listing()), refresh: vi.fn(), toast: vi.fn(), openFolder: vi.fn() }),
      open: vi.fn(),
      rename: vi.fn(),
      move: vi.fn(),
      duplicate: vi.fn(),
      remove: vi.fn(),
      use: vi.fn(),
      runServer: vi.fn(),
      runClient: vi.fn(),
      ...overrides,
    };
  }

  it('lists the built-in actions of one entry and runs each', () => {
    const env = menuEnv();
    const item = entryItem(entry());
    const actions = menuFor([item], env);
    expect(actions.map((action) => action.name)).toEqual(['open', 'download', 'rename', 'move', 'duplicate', 'delete']);
    expect(actions[1]).toMatchObject({ href: entry().download_url, download: 'logo.png' });
    expect(actions[5]?.danger).toBe(true);

    for (const action of actions) action.onSelect?.();
    expect(env.open).toHaveBeenCalledWith(item);
    expect(env.rename).toHaveBeenCalledWith(item);
    expect(env.move).toHaveBeenCalledWith([item]);
    expect(env.remove).toHaveBeenCalledWith([item]);
    expect(env.duplicate).toHaveBeenCalledWith([entry()]);
  });

  it('works on more than one entry, and on remote files', () => {
    const entries = [entryItem(entry({ id: 'a' })), entryItem(entry({ id: 'b', download_url: null }))];
    expect(menuFor(entries, menuEnv()).map((action) => action.name)).toEqual(['move', 'duplicate', 'delete']);

    const item = remoteItem(remote(), 'connections/marketing');
    const env = menuEnv();
    const remoteActions = menuFor([item], env);
    expect(remoteActions.map((action) => action.name)).toEqual(['open', 'open-online', 'use']);
    expect(remoteActions[1]?.href).toBe('https://acme.sharepoint.example/front.jpg');
    remoteActions[2]?.onSelect?.();
    expect(env.use).toHaveBeenCalledWith([item]);
    expect(menuFor([remoteItem(remote({ web_url: null }), '')], env).map((action) => action.name)).toEqual(['open', 'use']);
  });

  it('adds the server actions for entries, including the built-in sync actions', () => {
    const synced = entry({ id: 'SYNC', sync: { state: 'ready', connection: 'c1', synced_at: null, version: null } });
    const env = menuEnv();
    const actions = menuFor([entryItem(synced)], env);
    expect(actions.map((action) => action.name)).toEqual(['open', 'download', 'rename', 'move', 'duplicate', 'copy-to-cabinet', 'refresh', 'detach', 'delete']);

    const refresh = actions.find((action) => action.name === 'refresh');
    refresh?.onSelect?.();
    expect(env.runServer).toHaveBeenCalledWith(expect.objectContaining({ name: 'refresh', label: 'Refresh' }), [synced]);
  });

  it('keeps only the built-ins that the server lists', () => {
    const env = menuEnv({ serverActions: [act('rename', { label: 'Rename' })] });
    expect(menuFor([entryItem(entry())], env).map((action) => action.name)).toEqual(['open', 'rename']);
    expect(menuFor([entryItem(entry())], menuEnv({ serverActions: [act('rename')], hidden: ['rename'] })).map((action) => action.name)).not.toContain('rename');
  });

  it('matches the app actions to the kinds, the sources, and the selection', () => {
    const listed = [act('to-pdf', { label: 'Send as PDF', kinds: ['pdf'], sources: ['disk'], many: false }), act('tag', { label: 'Tag', danger: true })];
    const env = menuEnv({ serverActions: listed });
    const names = menuFor([entryItem(entry())], env).map((action) => action.name);
    expect(names).toContain('tag');
    expect(names).not.toContain('to-pdf');
    expect(menuFor([entryItem(entry({ kind: 'pdf' }))], env).map((action) => action.name)).toContain('to-pdf');
    expect(menuFor([entryItem(entry({ kind: 'pdf' })), entryItem(entry({ id: 'b', kind: 'pdf' }))], env).map((action) => action.name)).not.toContain('to-pdf');
    expect(menuFor([entryItem(entry({ source: 'youtube' }))], env).map((action) => action.name)).toContain('tag');
  });

  it('runs a client action with the selection, and honours when and many', () => {
    const run = vi.fn();
    const tag: ClientAction = { name: 'tag', label: 'Tag', group: 'tag', danger: true, run };
    const once: ClientAction = { name: 'once', label: 'Once', many: false, run };
    const never: ClientAction = { name: 'never', label: 'Never', when: () => false, run };
    const env = menuEnv({ clientActions: [tag, once, never] });
    const item = entryItem(entry());
    const actions = menuFor([item], env);
    expect(actions.map((action) => action.name)).toEqual(['open', 'download', 'rename', 'move', 'duplicate', 'tag', 'once', 'delete']);
    expect(actions.find((action) => action.name === 'tag')?.danger).toBe(true);
    actions.find((action) => action.name === 'tag')?.onSelect?.();
    expect(env.runClient).toHaveBeenCalledWith(tag, expect.objectContaining({ entries: [entry()] }));
    expect(menuFor([item, entryItem(entry({ id: 'b' }))], env).map((action) => action.name)).not.toContain('once');
    expect(menuFor([item], env).map((action) => action.name)).not.toContain('never');
  });

  it('is empty without targets', () => {
    expect(menuFor([], menuEnv())).toEqual([]);
  });
});

describe('serverActionsFor', () => {
  it('takes the server definition of a built-in when it sends one', () => {
    const actions = serverActionsFor(
      [entry({ sync: { state: 'ready', connection: 'c1', synced_at: null, version: null } })],
      [{ name: 'refresh', label: 'Sync now', icon: 'refresh', kinds: [], sources: [], many: true, confirm: null, danger: false, input: [] }],
      defaultLabels,
    );
    expect(actions.map((action) => action.name)).toEqual(['refresh']);
    expect(actions[0]?.label).toBe('Sync now');
  });

  it('leaves out the sync actions for local files', () => {
    expect(serverActionsFor([entry()], [], defaultLabels)).toEqual([]);
  });

  it('offers refresh to a source entry that is not a copy', () => {
    expect(serverActionsFor([entry({ source: 'youtube' })], [], defaultLabels).map((action) => action.name)).toEqual(['refresh']);
  });
});

describe('browserOperations', () => {
  it('makes a folder with a name that is free', async () => {
    const client = fakeClient(() => listing());
    const operations = browserOperations(client);

    await operations.createFolder('crm', [{ ...folder, name: 'New folder' }, { ...folder, name: 'New folder 2' }], 'New folder');
    expect(client.createFolder).toHaveBeenCalledWith('crm', 'New folder 3');

    await operations.createFolder('crm', [], 'New folder');
    expect(client.createFolder).toHaveBeenLastCalledWith('crm', 'New folder');
  });

  it('renames an entry and a folder, and reaches only an entry', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.updateEntry).mockResolvedValue(entry({ id: 'a', name: 'new.png' }));
    const operations = browserOperations(client);

    await expect(operations.rename(entryItem(entry({ id: 'a' })), 'new.png')).resolves.toMatchObject({ name: 'new.png' });
    expect(client.updateEntry).toHaveBeenCalledWith('a', { name: 'new.png' });

    await expect(operations.rename(folderItem(folder), 'brand')).resolves.toBeNull();
    expect(client.renameFolder).toHaveBeenCalledWith('crm/contacts/42/logos', 'brand');

    await expect(operations.remove([entryItem(entry({ id: 'a' })), folderItem(folder)])).resolves.toBeDefined();
    expect(client.deleteEntry).toHaveBeenCalledWith('a');
    expect(client.deleteFolder).toHaveBeenCalledWith('crm/contacts/42/logos');

    await expect(operations.rename(remoteItem(remote(), ''), 'x.png')).rejects.toThrow('has no entry');
  });

  it('moves what is not there yet, and skips a folder that holds the target', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.moveFolder).mockResolvedValue({ path: 'shared' });
    vi.mocked(client.updateEntry).mockResolvedValue(entry({ id: 'b', folder: 'shared' }));
    const operations = browserOperations(client);

    const moved = await operations.move(
      [
        entryItem(entry({ id: 'a', folder: 'shared' })),
        entryItem(entry({ id: 'b', folder: 'crm' })),
        folderItem({ ...folder, path: 'crm/contacts/42/logos' }),
      ],
      'shared',
    );

    expect(moved.map((item) => item.id)).toEqual(['b']);
    expect(client.updateEntry).toHaveBeenCalledWith('b', { folder: 'shared' });
    expect(client.moveFolder).toHaveBeenCalledWith('crm/contacts/42/logos', 'shared');

    const skipped = await operations.move([folderItem({ ...folder, path: 'crm/contacts/42/logos' })], 'crm/contacts/42/logos/sub');
    expect(skipped).toEqual([]);
    expect(client.moveFolder).toHaveBeenCalledTimes(1);

    await operations.move([entryItem(entry({ id: 'c' })), folderItem({ ...folder, path: 'drafts' })], '');
    expect(client.updateEntry).toHaveBeenLastCalledWith('c', { to_root: true });
    expect(client.moveFolder).toHaveBeenLastCalledWith('drafts', '');
  });

  it('copies entries and turns remote files into entries', async () => {
    const client = fakeClient(() => listing());
    const operations = browserOperations(client);

    await expect(operations.duplicate([entry({ id: 'a' })], 'shared')).resolves.toEqual([expect.objectContaining({ id: 'a-copy' })]);
    expect(client.duplicateEntry).toHaveBeenCalledWith('a', 'shared');

    await expect(operations.use([{ connection: 'c1', id: 'x' }], 'logos')).resolves.toEqual([expect.objectContaining({ id: 'entry-x' })]);
    expect(client.addRemote).toHaveBeenCalledWith('c1', 'x', 'logos');
  });
});

describe('applyResult', () => {
  it('shows the message and reloads', () => {
    const toast = vi.fn();
    const refresh = vi.fn();
    applyResult({ message: 'Sent to Acme Corp.', refresh: true, download_url: null, redirect_url: null, entries: [] }, { toast, refresh });
    expect(toast).toHaveBeenCalledWith('Sent to Acme Corp.');
    expect(refresh).toHaveBeenCalledOnce();
  });

  it('clicks a download link', () => {
    let clicked: string | undefined;
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
      clicked = this.href;
    });
    applyResult({ message: null, refresh: false, download_url: '/cabinet/entries/1/download', redirect_url: null, entries: [] }, { toast: vi.fn(), refresh: vi.fn() });
    expect(click).toHaveBeenCalledOnce();
    expect(clicked).toContain('/cabinet/entries/1/download');
    expect(document.querySelectorAll('a')).toHaveLength(0);
  });

  it('follows a redirect', () => {
    const assign = vi.fn();
    vi.stubGlobal('window', { location: { assign } });
    try {
      applyResult({ message: null, refresh: false, download_url: null, redirect_url: 'https://acme.example/oauth', entries: [] }, { toast: vi.fn(), refresh: vi.fn() });
      expect(assign).toHaveBeenCalledWith('https://acme.example/oauth');
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
