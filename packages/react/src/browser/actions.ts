import type { CabinetClient } from '../client';
import type { FolderInfo } from '../types';
import { isWithin, type Item } from './items';

/** Runs a request, reporting a failure instead of throwing it. `undefined` means it failed. */
export type Attempt = <T>(action: () => Promise<T>) => Promise<T | undefined>;

export function browserActions(client: CabinetClient, attempt: Attempt) {
  return {
    createFolder: (parent: string, siblings: FolderInfo[]) => attempt(() => client.createFolder(parent, uniqueName('New folder', siblings))),

    rename: (item: Item, name: string) =>
      attempt<unknown>(() => (item.type === 'folder' ? client.renameFolder(item.folder.path, name) : client.updateEntry(item.entry.id, { name }))),

    remove: (items: Item[]) =>
      attempt<unknown>(() => Promise.all(items.map((item) => (item.type === 'folder' ? client.deleteFolder(item.folder.path) : client.deleteEntry(item.entry.id))))),

    move: async (items: Item[], folder: string) => {
      const movable = items.filter((item) => (item.type === 'entry' ? item.entry.folder !== folder : !isWithin(folder, item.folder.path)));
      if (movable.length === 0) return;
      await attempt<unknown>(() =>
        Promise.all(
          movable.map((item) =>
            item.type === 'folder'
              ? client.moveFolder(item.folder.path, folder)
              : client.updateEntry(item.entry.id, folder === '' ? { to_root: true } : { folder }),
          ),
        ),
      );
    },

    addLink: (folder: string, url: string) => attempt(() => client.addLink(folder, url)),
  };
}

function uniqueName(base: string, folders: FolderInfo[]): string {
  const taken = new Set(folders.map((folder) => folder.name));
  let name = base;
  for (let number = 2; taken.has(name); number++) name = `${base} ${number}`;
  return name;
}
