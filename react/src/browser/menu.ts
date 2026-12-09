import type { ActionContext, ClientAction } from '../customize';
import type { Labels } from '../labels';
import type { ActionInfo, EntryData } from '../types';
import type { MenuAction } from './ContextMenu';
import { type Item, isEditable } from './items';

/** The built-in actions that run on the server through `POST /actions/{name}`. */
export const serverBuiltins = ['copy-to-cabinet', 'refresh', 'detach'] as const;

/** The built-in actions that the browser does with their own routes. */
export const routeBuiltins = ['download', 'rename', 'move', 'duplicate', 'delete'] as const;

const builtinNames: readonly string[] = [...serverBuiltins, ...routeBuiltins];

/**
 * Which built-in actions the server allows. When `Listing.actions` names a built-in action, the
 * list is complete for all of them, so an app can remove one on the server. Otherwise all show.
 */
function allowedBuiltins(listed: ActionInfo[]): (name: string) => boolean {
  const names = new Set(listed.map((action) => action.name));
  const complete = builtinNames.some((name) => names.has(name));
  return (name) => !complete || names.has(name);
}

const isRemoteEntry = (entry: EntryData) => entry.sync !== null;
const isSourceItem = (entry: EntryData) => entry.source !== 'disk' && entry.source !== 'record';

function builtinInfo(name: (typeof serverBuiltins)[number], labels: Labels): ActionInfo & { applies: (entry: EntryData) => boolean } {
  const base = { kinds: [], sources: [], many: true, confirm: null, danger: false, input: [] };
  switch (name) {
    case 'copy-to-cabinet':
      return {
        ...base,
        name,
        label: labels.copyToCabinet,
        icon: 'copy',
        input: [{ name: 'folder', label: labels.targetFolder, type: 'folder' }],
        applies: isRemoteEntry,
      };
    case 'refresh':
      return { ...base, name, label: labels.refresh, icon: 'refresh', applies: (entry) => isRemoteEntry(entry) || isSourceItem(entry) };
    case 'detach':
      return { ...base, name, label: labels.detach, icon: 'detach', applies: isRemoteEntry };
  }
}

function matches(action: ActionInfo, entries: EntryData[]): boolean {
  if (entries.length === 0 || (entries.length > 1 && !action.many)) return false;
  return entries.every(
    (entry) => (action.kinds.length === 0 || action.kinds.includes(entry.kind)) && (action.sources.length === 0 || action.sources.includes(entry.source)),
  );
}

/**
 * The server actions for the entries: the built-in sync actions, with the server's definition when
 * it sends one, then the app's own actions.
 */
export function serverActionsFor(entries: EntryData[], listed: ActionInfo[], labels: Labels): ActionInfo[] {
  const byName = new Map(listed.map((action) => [action.name, action]));
  const allowed = allowedBuiltins(listed);
  const builtins = serverBuiltins.flatMap((name) => {
    if (!allowed(name)) return [];
    const { applies, ...builtin } = builtinInfo(name, labels);
    const action = { ...builtin, ...byName.get(name) };
    return entries.every(applies) && matches(action, entries) ? [action] : [];
  });
  const own = listed.filter((action) => !builtinNames.includes(action.name) && matches(action, entries));
  return [...builtins, ...own];
}

export interface MenuEnv {
  labels: Labels;
  hidden: string[];
  serverActions: ActionInfo[];
  clientActions: ClientAction[];
  /** The context that client actions get. */
  context: (entries: EntryData[]) => ActionContext;
  open: (item: Item) => void;
  rename: (item: Item) => void;
  move: (items: Item[]) => void;
  duplicate: (entries: EntryData[]) => void;
  remove: (items: Item[]) => void;
  use: (items: Item[]) => void;
  runServer: (action: ActionInfo, entries: EntryData[]) => void;
  runClient: (action: ClientAction, context: ActionContext) => void;
}

/** The menu for `targets`: the clicked item, or the selection that holds it. */
export function menuFor(targets: Item[], env: MenuEnv): MenuAction[] {
  const { labels } = env;
  const [first] = targets;
  if (!first) return [];
  const single = targets.length === 1;
  const editable = targets.every(isEditable);
  const entries = targets.flatMap((item) => (item.type === 'entry' ? [item.entry] : []));
  const onlyEntries = entries.length === targets.length;
  const onlyRemote = targets.every((item) => item.type === 'remote');
  const allowed = allowedBuiltins(env.serverActions);
  const actions: MenuAction[] = [];

  if (single) actions.push({ name: 'open', label: labels.open, group: 'open', onSelect: () => env.open(first) });
  if (single && first.type === 'remote' && first.remote.web_url) {
    actions.push({ name: 'open-online', label: labels.openOnline, icon: 'external', group: 'open', href: first.remote.web_url });
  }
  if (single && first.type === 'entry' && first.entry.download_url) {
    actions.push({ name: 'download', label: labels.download, icon: 'download', group: 'open', href: first.entry.download_url, download: first.entry.name });
  }
  if (onlyRemote) actions.push({ name: 'use', label: labels.use, icon: 'copy', group: 'file', onSelect: () => env.use(targets) });
  if (single && editable) actions.push({ name: 'rename', label: labels.rename, icon: 'rename', group: 'file', onSelect: () => env.rename(first) });
  if (editable) actions.push({ name: 'move', label: labels.move, icon: 'move', group: 'file', onSelect: () => env.move(targets) });
  if (onlyEntries) actions.push({ name: 'duplicate', label: labels.duplicate, icon: 'duplicate', group: 'file', onSelect: () => env.duplicate(entries) });

  if (onlyEntries) {
    for (const action of serverActionsFor(entries, env.serverActions, labels)) {
      const group = (serverBuiltins as readonly string[]).includes(action.name) ? 'sync' : 'server';
      actions.push({ name: action.name, label: action.label, icon: action.icon, group, danger: action.danger, onSelect: () => env.runServer(action, entries) });
    }
    const context = env.context(entries);
    for (const action of env.clientActions) {
      if (!single && !action.many) continue;
      if (action.when && !action.when(context)) continue;
      actions.push({
        name: action.name,
        label: action.label,
        icon: action.icon,
        group: action.group ?? 'client',
        danger: action.danger,
        onSelect: () => env.runClient(action, context),
      });
    }
  }

  if (editable) actions.push({ name: 'delete', label: labels.delete, icon: 'delete', group: 'delete', danger: true, onSelect: () => env.remove(targets) });
  return actions.filter(
    (action) => !env.hidden.includes(action.name) && (!(routeBuiltins as readonly string[]).includes(action.name) || allowed(action.name)),
  );
}
