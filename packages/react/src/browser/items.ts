import type { EntryData, FolderInfo } from '../types';

/** A folder or an entry as the browser shows it. The key is unique across both. */
export type Item = { type: 'folder'; key: string; folder: FolderInfo } | { type: 'entry'; key: string; entry: EntryData };

export function folderItem(folder: FolderInfo): Item {
  return { type: 'folder', key: `folder:${folder.path}`, folder };
}

export function entryItem(entry: EntryData): Item {
  return { type: 'entry', key: `entry:${entry.id}`, entry };
}

export function itemName(item: Item): string {
  return item.type === 'folder' ? item.folder.label : item.entry.name;
}

/** Entries can always be tried: the server decides. Folders say so themselves. */
export function isEditable(item: Item): boolean {
  return item.type === 'entry' || item.folder.editable;
}

export function isWithin(path: string, root: string): boolean {
  return root === '' || path === root || path.startsWith(`${root}/`);
}
