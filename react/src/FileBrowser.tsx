import {
  type ClipboardEvent,
  type DragEvent,
  type HTMLAttributes,
  type KeyboardEvent,
  type MouseEvent,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import { ActionDialog, type DialogSpec } from './browser/ActionDialog';
import { applyResult, browserOperations, type RemoteRef, remoteDragType } from './browser/actions';
import { Breadcrumbs } from './browser/Breadcrumbs';
import { ContextMenu } from './browser/ContextMenu';
import { DetailsPanel } from './browser/DetailsPanel';
import { ItemView } from './browser/ItemView';
import { isEditable, isReadOnlyFolder, isWithin, type Item, itemName, listingItems } from './browser/items';
import { type MenuEnv, menuFor } from './browser/menu';
import { RemotePreview } from './browser/RemotePreview';
import { Toasts, useToasts } from './browser/Toasts';
import { Toolbar, type View } from './browser/Toolbar';
import { UploadsTray } from './browser/UploadsTray';
import { useCabinet } from './context';
import { type ActionContext, type Customization, CustomizationScope, type ResolvedCustomization, useCustomization, useLabels } from './customize';
import { FilePreview } from './FilePreview';
import { rulesHint } from './format';
import { asCabinetError, type SelectionMode, useFolder, useSelection, useUpload } from './hooks';
import { Modal } from './Modal';
import type { ActionInfo, EntryData, Kind, RemoteItemData } from './types';

export interface FileBrowserProps<V extends string = string> extends Customization {
  /** The folder the user cannot go above. Breadcrumbs start there. Default: the root, `''`. */
  root?: string;
  /** The folder to show, for a controlled browser. */
  path?: string;
  onPathChange?: (path: string) => void;
  /** The view to start with. The toolbar switches it. */
  view?: View;
  /** The variant to show on tiles. Default: the entry's first variant. */
  thumbnail?: V;
  selectable?: SelectionMode;
  /** The kinds of entries and remote files that can be selected. Default: all. */
  accept?: Kind[];
  /** Called with the selected entries, and the selected remote files of a mount. */
  onSelectionChange?: (entries: EntryData[], remote: RemoteItemData[]) => void;
  /** Called when an entry is opened. Default: a preview dialog. */
  onOpen?: (entry: EntryData) => void;
  /** Called when a remote file is opened. Default: a preview dialog. */
  onOpenRemote?: (item: RemoteItemData) => void;
  height?: number | string;
  className?: string;
}

/** Shows one folder at a time: folders, entries, and the remote files of mounts. */
export function FileBrowser<V extends string = string>({
  actions,
  hideActions,
  slots,
  components,
  previews,
  on,
  labels,
  ...props
}: FileBrowserProps<V>) {
  const custom = useCustomization({ actions, hideActions, slots, components, previews, on, labels });
  return (
    <CustomizationScope value={custom}>
      <Browser {...props} custom={custom} />
    </CustomizationScope>
  );
}

interface Menu {
  item: Item;
  x: number;
  y: number;
}

const pendingPoll = 5000;

function Browser<V extends string>({
  root = '',
  path,
  onPathChange,
  view: initialView = 'grid',
  thumbnail,
  selectable = 'multiple',
  accept,
  onSelectionChange,
  onOpen,
  onOpenRemote,
  height,
  className,
  custom,
}: Omit<FileBrowserProps<V>, keyof Customization> & { custom: ResolvedCustomization }) {
  const { client, theme } = useCabinet();
  const { labels, slots, components } = custom;
  const on = useLatest(custom.on);
  const [innerPath, setInnerPath] = useState(root);
  const wanted = path ?? innerPath;
  const current = isWithin(wanted, root) ? wanted : root;

  const [view, setView] = useState(initialView);
  const [searchInput, setSearchInput] = useState('');
  const search = useDebounced(searchInput.trim(), 250);
  const { listing, loading, error, refresh, loadMore, loadingMore } = useFolder(current, { search });
  const fresh = listing?.folder.path === current ? listing : null;
  const readOnly = isReadOnlyFolder(fresh?.folder);

  const selection = useSelection(selectable);
  const toasts = useToasts();
  const [renaming, setRenaming] = useState<string | null>(null);
  const [menu, setMenu] = useState<Menu | null>(null);
  const [deleting, setDeleting] = useState<Item[] | null>(null);
  const [dialog, setDialog] = useState<DialogSpec | null>(null);
  const [previewing, setPreviewing] = useState<EntryData | null>(null);
  const [previewingRemote, setPreviewingRemote] = useState<RemoteItemData | null>(null);
  const [dropTarget, setDropTarget] = useState<string | null>(null);
  const dragged = useRef<Item[]>([]);
  const content = useRef<HTMLDivElement>(null);
  const operations = useMemo(() => browserOperations(client), [client]);

  const uploads = useUpload(current, {
    onSettled: (stored) => {
      refresh();
      if (stored.length > 0) on.current.added?.(stored.map((result) => result.entry));
    },
  });

  const items = useMemo(() => (fresh ? listingItems(fresh) : []), [fresh]);
  const accepted = (item: Item) => item.type === 'folder' || !accept?.length || accept.includes(item.type === 'entry' ? item.entry.kind : item.remote.kind);
  const canSelect = (item: Item) => selectable !== 'none' && accepted(item);
  const order = items.filter(canSelect).map((item) => item.key);
  const selectedItems = items.filter((item) => selection.isSelected(item.key));

  const [selectedEntries, selectedRemote] = useMemo(() => {
    const chosen = items.filter((item) => selection.keys.includes(item.key));
    return [
      chosen.flatMap((item) => (item.type === 'entry' ? [item.entry] : [])),
      chosen.flatMap((item) => (item.type === 'remote' ? [item.remote] : [])),
    ];
  }, [items, selection.keys]);
  const reportSelection = useLatest(onSelectionChange);
  useEffect(() => {
    reportSelection.current?.(selectedEntries, selectedRemote);
    on.current.selectionChanged?.(selectedEntries, selectedRemote);
  }, [selectedEntries, selectedRemote, reportSelection, on]);

  const { clear: clearSelection } = selection;
  useEffect(() => {
    clearSelection();
    setRenaming(null);
  }, [current, clearSelection]);

  const { push: toast } = toasts;
  const reportError = useCallback(
    (error: unknown) => {
      const failure = asCabinetError(error);
      toast(failure.message);
      on.current.error?.(failure);
    },
    [toast, on],
  );

  useEffect(() => {
    if (error && listing?.folder.path === current) reportError(error);
  }, [error, listing, current, reportError]);

  // Copies of remote files arrive in the background. Reload until none is pending.
  const pending = fresh?.entries.some((entry) => entry.sync?.state === 'pending') ?? false;
  useEffect(() => {
    if (!pending) return;
    const timer = setTimeout(refresh, pendingPoll);
    return () => clearTimeout(timer);
  }, [pending, fresh, refresh]);

  const navigate = useCallback(
    (next: string) => {
      if (!isWithin(next, root)) return;
      if (path === undefined) setInnerPath(next);
      onPathChange?.(next);
      on.current.folderChanged?.(next);
      setSearchInput('');
    },
    [root, path, onPathChange, on],
  );

  async function attempt<T>(action: () => Promise<T>): Promise<T | undefined> {
    try {
      return await action();
    } catch (error) {
      reportError(error);
      return undefined;
    }
  }

  /** A folder to start a folder input at: the current one, unless nothing can go there. */
  const startFolder = readOnly ? root : current;
  const folderInput = { name: 'folder', label: labels.targetFolder, type: 'folder' as const };

  async function createFolder() {
    const created = await attempt(() => operations.createFolder(current, fresh?.folders ?? [], labels.newFolderName));
    refresh();
    if (created) setRenaming(`folder:${created.path}`);
  }

  async function rename(item: Item, name: string) {
    const renamed = await attempt(() => operations.rename(item, name));
    refresh();
    if (renamed) on.current.updated?.([renamed]);
  }

  async function remove(targets: Item[]) {
    setDeleting(null);
    if ((await attempt(() => operations.remove(targets))) === undefined) return refresh();
    selection.clear();
    refresh();
    on.current.deleted?.({
      entries: targets.flatMap((item) => (item.type === 'entry' ? [item.entry] : [])),
      folders: targets.flatMap((item) => (item.type === 'folder' ? [item.folder] : [])),
    });
  }

  async function move(targets: Item[], folder: string) {
    const moved = await operations.move(targets, folder);
    refresh();
    if (moved.length > 0) on.current.updated?.(moved);
  }

  async function use(remote: RemoteRef[], folder: string) {
    const entries = await operations.use(remote, folder);
    refresh();
    on.current.added?.(entries);
  }

  async function addLink(url: string) {
    const stored = await attempt(() => client.addLink(current, url));
    refresh();
    if (stored) on.current.added?.([stored.entry]);
    return stored !== undefined;
  }

  function open(item: Item) {
    if (item.type === 'folder') return navigate(item.folder.path);
    if (item.type === 'remote') return onOpenRemote ? onOpenRemote(item.remote) : setPreviewingRemote(item.remote);
    on.current.opened?.(item.entry);
    if (onOpen) onOpen(item.entry);
    else setPreviewing(item.entry);
  }

  function targetsOf(item: Item): Item[] {
    return selection.isSelected(item.key) ? selectedItems : [item];
  }

  function askDelete(item: Item) {
    const targets = targetsOf(item).filter(isEditable);
    if (targets.length > 0) setDeleting(targets);
  }

  function actionContext(entries: EntryData[]): ActionContext {
    return { entries, folder: fresh?.folder ?? null, client, refresh, toast: (message) => toast(message, 'info'), openFolder: navigate };
  }

  function runServer(action: ActionInfo, entries: EntryData[]) {
    const run = async (values: Record<string, string>) => {
      const ids = entries.map((entry) => entry.id);
      const result = await client.runAction(action.name, ids, action.input.length > 0 ? values : undefined);
      applyResult(result, { toast: (message) => toast(message, 'info'), refresh });
      on.current.actionDone?.(action.name, result, entries);
    };
    if (!action.confirm && action.input.length === 0) return void attempt(() => run({}));
    setDialog({
      title: action.label.replace(/…$/, ''),
      confirm: action.confirm,
      inputs: action.input,
      danger: action.danger,
      submit: action.name === 'copy-to-cabinet' ? labels.copyHere : action.label.replace(/…$/, ''),
      initial: Object.fromEntries(action.input.filter((input) => input.type === 'folder').map((input) => [input.name, startFolder])),
      run,
    });
  }

  function folderDialog(title: string, submit: string, run: (folder: string) => Promise<void>) {
    setDialog({ title, confirm: null, inputs: [folderInput], danger: false, submit, initial: { folder: startFolder }, run: ({ folder = startFolder }) => run(folder) });
  }

  const menuEnv: MenuEnv = {
    labels,
    hidden: custom.hideActions,
    serverActions: fresh?.actions ?? [],
    clientActions: custom.actions,
    context: actionContext,
    open,
    rename: (item) => setRenaming(item.key),
    move: (targets) => folderDialog(labels.moveTitle(targets.length), labels.moveHere, (folder) => move(targets, folder)),
    duplicate: (entries) =>
      folderDialog(labels.duplicateTitle(entries.length), labels.duplicateHere, async (folder) => {
        const copies = await operations.duplicate(entries, folder);
        refresh();
        on.current.added?.(copies);
      }),
    remove: (targets) => setDeleting(targets),
    use: (targets) =>
      folderDialog(labels.useTitle(targets.length), labels.addHere, (folder) =>
        use(targets.flatMap((item) => (item.type === 'remote' ? [item.remote] : [])), folder),
      ),
    runServer,
    runClient: (action, context) =>
      void attempt(async () => {
        await action.run(context);
        on.current.actionDone?.(action.name, null, context.entries);
      }),
  };

  function showMenu(item: Item, x: number, y: number) {
    if (canSelect(item) && !selection.isSelected(item.key)) selection.select(item.key, order);
    setMenu({ item, x: Math.min(x, window.innerWidth - 220), y: Math.min(y, window.innerHeight - 240) });
  }

  function closeMenu() {
    if (menu) itemElement(content.current, menu.item.key)?.focus();
    setMenu(null);
  }

  function dropHandlers(folder: string) {
    return {
      onDragOver(event: DragEvent<HTMLElement>) {
        const files = hasType(event, 'Files');
        const remote = hasType(event, remoteDragType);
        if (!files && !remote && (dragged.current.length === 0 || folder === current)) return;
        event.preventDefault();
        event.stopPropagation();
        event.dataTransfer.dropEffect = files || remote ? 'copy' : 'move';
        setDropTarget(folder);
      },
      onDragLeave() {
        setDropTarget((target) => (target === folder ? null : target));
      },
      onDrop(event: DragEvent<HTMLElement>) {
        event.preventDefault();
        event.stopPropagation();
        setDropTarget(null);
        const files = Array.from(event.dataTransfer.files);
        const remote = dragged.current.length > 0 ? remoteRefs(dragged.current) : parseRemote(event.dataTransfer.getData(remoteDragType));
        const local = dragged.current.filter((item) => item.type !== 'remote');
        dragged.current = [];
        if (files.length > 0) return void uploads.upload(files, folder);
        if (local.length > 0) void attempt(() => move(local, folder));
        if (remote.length > 0) void attempt(() => use(remote, folder));
      },
    };
  }

  function onItemKeyDown(event: KeyboardEvent<HTMLDivElement>, item: Item) {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
    if (step !== undefined) {
      event.preventDefault();
      focusSibling(event.currentTarget, step);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      open(item);
    } else if (event.key === ' ' && canSelect(item)) {
      event.preventDefault();
      selection.select(item.key, order, { toggle: true });
    } else if (event.key === 'F2' && isEditable(item) && !custom.hideActions.includes('rename')) {
      event.preventDefault();
      setRenaming(item.key);
    } else if ((event.key === 'Delete' || event.key === 'Backspace') && isEditable(item) && !custom.hideActions.includes('delete')) {
      event.preventDefault();
      askDelete(item);
    }
  }

  function itemEvents(item: Item): HTMLAttributes<HTMLDivElement> {
    const dropsHere = item.type === 'folder' && !isReadOnlyFolder(item.folder);
    return {
      onClick(event) {
        if (canSelect(item)) selection.select(item.key, order, { toggle: event.metaKey || event.ctrlKey, range: event.shiftKey });
      },
      onDoubleClick: () => open(item),
      onKeyDown: (event) => onItemKeyDown(event, item),
      onContextMenu(event) {
        event.preventDefault();
        // The menu key and Shift+F10 fire the event without a pointer position.
        const rect = event.currentTarget.getBoundingClientRect();
        const fromKeyboard = event.clientX === 0 && event.clientY === 0;
        showMenu(item, fromKeyboard ? rect.left : event.clientX, fromKeyboard ? rect.bottom : event.clientY);
      },
      draggable: renaming !== item.key,
      onDragStart(event) {
        dragged.current = targetsOf(item).filter((target) => isEditable(target) || target.type === 'remote');
        if (dragged.current.length === 0) return event.preventDefault();
        const remote = remoteRefs(dragged.current);
        event.dataTransfer.effectAllowed = remote.length > 0 ? 'copyMove' : 'move';
        event.dataTransfer.setData('text/plain', dragged.current.map(itemName).join('\n'));
        if (remote.length > 0) event.dataTransfer.setData(remoteDragType, JSON.stringify(remote));
      },
      onDragEnd() {
        dragged.current = [];
        setDropTarget(null);
      },
      ...(dropsHere ? dropHandlers(item.folder.path) : {}),
    };
  }

  function onContentKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (isTextField(event.target)) return;
    if (event.key === 'Escape') selection.clear();
    if (event.key === 'a' && (event.metaKey || event.ctrlKey) && selectable === 'multiple') {
      event.preventDefault();
      selection.set(order);
    }
  }

  function onPaste(event: ClipboardEvent<HTMLDivElement>) {
    if (isTextField(event.target) || readOnly) return;
    const files = Array.from(event.clipboardData.files);
    const text = event.clipboardData.getData('text').trim();
    if (files.length > 0) {
      event.preventDefault();
      void uploads.upload(files);
    } else if (looksLikeLink(text)) {
      event.preventDefault();
      void addLink(text);
    }
  }

  const crumbs = (listing?.breadcrumbs ?? []).filter((crumb) => isWithin(crumb.path, root));
  const hint = fresh && !readOnly ? rulesHint(fresh.rules) : '';
  const details = selectedItems.length === 1 && selectedItems[0]?.type === 'entry' ? selectedItems[0].entry : null;
  const slotProps = { folder: fresh?.folder ?? null, selection: selectedEntries, refresh };
  const ToolbarStart = slots.toolbarStart;
  const ToolbarEnd = slots.toolbarEnd;
  const PreviewToolbar = slots.previewToolbar;

  function emptyState() {
    if (components.Empty) return <components.Empty folder={fresh?.folder ?? null} search={search} />;
    const Extra = slots.empty;
    return (
      <div className="cab-state">
        <p>{search ? labels.noMatch(search) : labels.empty}</p>
        {!search && <p className="cab-muted">{readOnly ? labels.emptyReadOnly : labels.emptyHint}</p>}
        {Extra && <Extra folder={fresh?.folder ?? null} search={search} />}
      </div>
    );
  }

  function body() {
    if (!fresh && error && !loading) {
      return (
        <div className="cab-state">
          <p>{error.message}</p>
          <button type="button" className="cab-button" onClick={refresh}>
            {labels.tryAgain}
          </button>
        </div>
      );
    }
    if (!fresh) {
      return Array.from({ length: 8 }, (_, index) => <div key={index} className="cab-skeleton" aria-hidden="true" />);
    }
    if (items.length === 0) return emptyState();
    return items.map((item) => (
      <ItemView
        key={item.key}
        item={item}
        view={view}
        thumbnail={thumbnail}
        selected={selection.isSelected(item.key)}
        disabled={!accepted(item)}
        renaming={renaming === item.key}
        dropping={dropTarget !== null && item.type === 'folder' && dropTarget === item.folder.path}
        events={itemEvents(item)}
        onMore={(event: MouseEvent<HTMLButtonElement>) => {
          event.stopPropagation();
          const rect = event.currentTarget.getBoundingClientRect();
          showMenu(item, rect.left, rect.bottom);
        }}
        onRename={(name) => {
          setRenaming(null);
          if (name !== null) void rename(item, name);
        }}
      />
    ));
  }

  return (
    <div className={['cab-root cab-browser', className].filter(Boolean).join(' ')} data-theme={theme} style={{ height }} onPaste={onPaste}>
      <Breadcrumbs crumbs={crumbs} dropTarget={dropTarget} onNavigate={navigate} dropHandlers={dropHandlers} />
      <Toolbar
        rules={fresh?.rules ?? null}
        readOnly={readOnly}
        search={searchInput}
        view={view}
        start={ToolbarStart && <ToolbarStart {...slotProps} />}
        end={ToolbarEnd && <ToolbarEnd {...slotProps} />}
        onSearch={setSearchInput}
        onView={setView}
        onNewFolder={createFolder}
        onUpload={(files) => void uploads.upload(files)}
        onAddLink={addLink}
      />
      {hint && <p className="cab-hint">{hint}</p>}
      <div className="cab-body">
        <div className="cab-main">
          <div
            ref={content}
            className="cab-content"
            role="listbox"
            aria-label={fresh?.folder.label || labels.files}
            aria-multiselectable={selectable === 'multiple'}
            aria-busy={loading}
            tabIndex={-1}
            data-view={view}
            data-drop={dropTarget === current || undefined}
            onKeyDown={onContentKeyDown}
            onClick={(event) => event.target === event.currentTarget && selection.clear()}
            {...(readOnly ? {} : dropHandlers(current))}
          >
            {view === 'list' && fresh && items.length > 0 && <ListHeader />}
            {body()}
          </div>
          {fresh?.cursor && (
            <div className="cab-load-more">
              <button type="button" className="cab-button" disabled={loadingMore} aria-busy={loadingMore} onClick={loadMore}>
                {labels.loadMore}
              </button>
            </div>
          )}
        </div>
        {details && selectable !== 'none' && <DetailsPanel entry={details} />}
      </div>
      <UploadsTray uploads={uploads.uploads} onClear={uploads.clear} />
      <Toasts toasts={toasts.toasts} onDismiss={toasts.dismiss} />
      {menu && <ContextMenu x={menu.x} y={menu.y} label={itemName(menu.item)} actions={menuFor(targetsOf(menu.item), menuEnv)} onClose={closeMenu} />}
      <ActionDialog spec={dialog} root={root} onClose={() => setDialog(null)} onError={(failure) => on.current.error?.(failure)} />
      <Modal
        open={deleting !== null}
        onClose={() => setDeleting(null)}
        title={deleting?.length === 1 && deleting[0] ? labels.deleteOne(itemName(deleting[0])) : labels.deleteMany(deleting?.length ?? 0)}
        footer={
          <>
            <button type="button" className="cab-button" data-autofocus onClick={() => setDeleting(null)}>
              {labels.cancel}
            </button>
            <button type="button" className="cab-button cab-button-danger" onClick={() => deleting && void remove(deleting)}>
              {labels.delete}
            </button>
          </>
        }
      >
        <p>{deleting?.some((item) => item.type === 'folder') ? labels.deleteFoldersWarning : labels.cannotUndo}</p>
      </Modal>
      <Modal
        open={previewing !== null}
        onClose={() => setPreviewing(null)}
        title={previewing?.name ?? ''}
        className="cab-preview-modal"
        footer={
          previewing && (PreviewToolbar || previewing.download_url) ? (
            <>
              {PreviewToolbar && <PreviewToolbar entry={previewing} />}
              {previewing.download_url && (
                <a className="cab-button" href={previewing.download_url} download={previewing.name}>
                  {labels.download}
                </a>
              )}
            </>
          ) : undefined
        }
      >
        {previewing && <FilePreview entry={previewing} />}
      </Modal>
      <Modal open={previewingRemote !== null} onClose={() => setPreviewingRemote(null)} title={previewingRemote?.name ?? ''} className="cab-preview-modal">
        {previewingRemote && <RemotePreview item={previewingRemote} />}
      </Modal>
    </div>
  );
}

function ListHeader() {
  const labels = useLabels();
  return (
    <div className="cab-list-header" aria-hidden="true">
      <span />
      <span>{labels.name}</span>
      <span>{labels.kind}</span>
      <span>{labels.size}</span>
      <span>{labels.added}</span>
    </div>
  );
}

function remoteRefs(items: Item[]): RemoteRef[] {
  return items.flatMap((item) => (item.type === 'remote' ? [{ connection: item.remote.connection, id: item.remote.id }] : []));
}

function parseRemote(data: string): RemoteRef[] {
  if (!data) return [];
  try {
    const parsed = JSON.parse(data) as unknown;
    return Array.isArray(parsed)
      ? parsed.filter((item): item is RemoteRef => typeof item?.connection === 'string' && typeof item?.id === 'string')
      : [];
  } catch {
    return [];
  }
}

function useDebounced(value: string, delay: number): string {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    if (value === '') {
      setDebounced('');
      return;
    }
    const timer = setTimeout(() => setDebounced(value), delay);
    return () => clearTimeout(timer);
  }, [value, delay]);
  return debounced;
}

function useLatest<T>(value: T) {
  const ref = useRef(value);
  useEffect(() => {
    ref.current = value;
  });
  return ref;
}

function hasType(event: DragEvent, type: string): boolean {
  return Array.from(event.dataTransfer.types).includes(type);
}

function looksLikeLink(text: string): boolean {
  return /^[a-z][a-z0-9+.-]*:\S+$/i.test(text);
}

function isTextField(target: EventTarget): boolean {
  return target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement || (target instanceof HTMLElement && target.isContentEditable);
}

function itemElement(container: HTMLElement | null, key: string): HTMLElement | undefined {
  return Array.from(container?.querySelectorAll<HTMLElement>('[data-key]') ?? []).find((element) => element.dataset.key === key);
}

function focusSibling(element: HTMLElement, step: number) {
  const siblings = Array.from(element.parentElement?.querySelectorAll<HTMLElement>(':scope > [data-key]') ?? []);
  siblings[siblings.indexOf(element) + step]?.focus();
}
