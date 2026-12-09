import type { CabinetClient } from '../client';
import type { ActionResult, EntryData, FolderInfo } from '../types';
import { isWithin, type Item } from './items';

/** Runs a request, reporting a failure instead of throwing it. `undefined` means it failed. */
export type Attempt = <T>(action: () => Promise<T>) => Promise<T | undefined>;

/** A remote file to use, by connection and item ID. */
export interface RemoteRef {
  connection: string;
  id: string;
}

/** The requests behind the browser's built-in actions. They throw on failure. */
export function browserOperations(client: CabinetClient) {
  return {
    createFolder: (parent: string, siblings: FolderInfo[], name: string) => client.createFolder(parent, uniqueName(name, siblings)),

    /** Resolves with the renamed entry, or `null` for a folder. */
    rename: async (item: Item, name: string): Promise<EntryData | null> => {
      if (item.type === 'folder') {
        await client.renameFolder(item.folder.path, name);
        return null;
      }
      return client.updateEntry(entryId(item), { name });
    },

    remove: (items: Item[]) =>
      Promise.all(items.map((item) => (item.type === 'folder' ? client.deleteFolder(item.folder.path) : client.deleteEntry(entryId(item))))),

    /** Resolves with the entries that moved. */
    move: async (items: Item[], folder: string): Promise<EntryData[]> => {
      const movable = items.filter((item) =>
        item.type === 'entry' ? item.entry.folder !== folder : item.type === 'folder' && !isWithin(folder, item.folder.path),
      );
      const moved = await Promise.all(
        movable.map((item) =>
          item.type === 'folder'
            ? client.moveFolder(item.folder.path, folder).then(() => null)
            : client.updateEntry(entryId(item), folder === '' ? { to_root: true } : { folder }),
        ),
      );
      return moved.filter((entry): entry is EntryData => entry !== null);
    },

    duplicate: (entries: EntryData[], folder: string) => Promise.all(entries.map((entry) => client.duplicateEntry(entry.id, folder))),

    /** Makes entries of remote files in `folder`. Resolves with the entries. */
    use: async (remote: RemoteRef[], folder?: string): Promise<EntryData[]> => {
      const stored = await Promise.all(remote.map((item) => client.addRemote(item.connection, item.id, folder)));
      return stored.map((result) => result.entry);
    },
  };
}

function entryId(item: Item): string {
  if (item.type !== 'entry') throw new Error(`A ${item.type} item has no entry.`);
  return item.entry.id;
}

/** Shows the message, reloads, and follows the download or redirect URL of a server action. */
export function applyResult(result: ActionResult, { toast, refresh }: { toast: (message: string) => void; refresh: () => void }) {
  if (result.message) toast(result.message);
  if (result.refresh) refresh();
  if (result.download_url) startDownload(result.download_url);
  if (result.redirect_url) window.location.assign(result.redirect_url);
}

function startDownload(url: string) {
  const link = document.createElement('a');
  link.href = url;
  link.download = '';
  link.rel = 'noopener';
  document.body.append(link);
  link.click();
  link.remove();
}

function uniqueName(base: string, folders: FolderInfo[]): string {
  const taken = new Set(folders.map((folder) => folder.name));
  let name = base;
  for (let number = 2; taken.has(name); number++) name = `${base} ${number}`;
  return name;
}

/** The drag data type for remote files, so another browser on the page can take them. */
export const remoteDragType = 'application/x-cabinet-remote';
