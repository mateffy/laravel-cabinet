import type { BrowserItem } from '../customize';
import type { EntryData, FolderInfo, Listing, RemoteItemData } from '../types';

export type Item = BrowserItem;

export function folderItem(folder: FolderInfo): Item {
  return { type: 'folder', key: `folder:${folder.path}`, folder };
}

export function entryItem(entry: EntryData): Item {
  return { type: 'entry', key: `entry:${entry.id}`, entry };
}

export function remoteItem(remote: RemoteItemData, folder: string): Item {
  return { type: 'remote', key: `remote:${remote.connection}:${remote.id}`, remote, folder };
}

/**
 * The items of a listing: folders, then entries, then remote files. A remote folder that the
 * server sends in `remote` becomes a folder of the mount. A remote file with an entry in the
 * listing shows as that entry.
 */
export function listingItems(listing: Listing): Item[] {
  const base = listing.folder.path;
  const folderPaths = new Set(listing.folders.map((folder) => folder.path));
  const entryIds = new Set(listing.entries.map((entry) => entry.id));
  const remoteFolders: FolderInfo[] = [];
  const remoteFiles: Item[] = [];
  for (const remote of listing.remote ?? []) {
    if (remote.folder) {
      const path = base === '' ? remote.name : `${base}/${remote.name}`;
      if (!folderPaths.has(path)) remoteFolders.push({ path, name: remote.name, label: remote.name, kind: 'mount', editable: false });
    } else if (!remote.entry_id || !entryIds.has(remote.entry_id)) {
      remoteFiles.push(remoteItem(remote, base));
    }
  }
  return [...[...listing.folders, ...remoteFolders].map(folderItem), ...listing.entries.map(entryItem), ...remoteFiles];
}

export function itemName(item: Item): string {
  switch (item.type) {
    case 'folder':
      return item.folder.label;
    case 'entry':
      return item.entry.name;
    case 'remote':
      return item.remote.name;
  }
}

/** Entries can always be tried: the server decides. Folders say so themselves. Remote files are read-only. */
export function isEditable(item: Item): boolean {
  if (item.type === 'remote') return false;
  return item.type === 'entry' || item.folder.editable;
}

/** Mounts and feeds show remote files. Users cannot add to them. */
export function isReadOnlyFolder(folder: FolderInfo | null | undefined): boolean {
  return folder?.kind === 'mount' || folder?.kind === 'feed';
}

export function isWithin(path: string, root: string): boolean {
  return root === '' || path === root || path.startsWith(`${root}/`);
}

/** Merges the next page of a listing into the pages before it. */
export function appendPage(listing: Listing, page: Listing): Listing {
  const folders = new Set(listing.folders.map((folder) => folder.path));
  const entries = new Set(listing.entries.map((entry) => entry.id));
  const remote = new Set(listing.remote.map((item) => `${item.connection}:${item.id}`));
  return {
    ...listing,
    folders: [...listing.folders, ...page.folders.filter((folder) => !folders.has(folder.path))],
    entries: [...listing.entries, ...page.entries.filter((entry) => !entries.has(entry.id))],
    remote: [...listing.remote, ...page.remote.filter((item) => !remote.has(`${item.connection}:${item.id}`))],
    cursor: page.cursor,
  };
}
