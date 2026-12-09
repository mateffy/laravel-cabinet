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
import { type Attempt, browserActions } from './browser/actions';
import { Breadcrumbs } from './browser/Breadcrumbs';
import { ContextMenu, type MenuAction } from './browser/ContextMenu';
import { DetailsPanel } from './browser/DetailsPanel';
import { ItemView } from './browser/ItemView';
import { entryItem, folderItem, isEditable, isWithin, type Item, itemName } from './browser/items';
import { Toasts, useToasts } from './browser/Toasts';
import { Toolbar, type View } from './browser/Toolbar';
import { UploadsTray } from './browser/UploadsTray';
import { useCabinet } from './context';
import { FilePreview } from './FilePreview';
import { rulesHint } from './format';
import { asCabinetError, type SelectionMode, useFolder, useSelection, useUpload } from './hooks';
import { Modal } from './Modal';
import type { EntryData, Kind } from './types';

export interface FileBrowserProps<V extends string = string> {
  /** The folder the user can't go above. Breadcrumbs start there. Default: the root, `''`. */
  root?: string;
  /** The folder to show, for a controlled browser. */
  path?: string;
  onPathChange?: (path: string) => void;
  /** The view to start with. The toolbar switches it. */
  view?: View;
  /** The variant to show on tiles. Default: the entry's first variant. */
  thumbnail?: V;
  selectable?: SelectionMode;
  /** The kinds of entries that can be selected. Default: all. */
  accept?: Kind[];
  onSelectionChange?: (entries: EntryData[]) => void;
  /** Called when an entry is opened. Default: a preview dialog. */
  onOpen?: (entry: EntryData) => void;
  height?: number | string;
  className?: string;
}

interface Menu {
  item: Item;
  x: number;
  y: number;
}

export function FileBrowser<V extends string = string>({
  root = '',
  path,
  onPathChange,
  view: initialView = 'grid',
  thumbnail,
  selectable = 'multiple',
  accept,
  onSelectionChange,
  onOpen,
  height,
  className,
}: FileBrowserProps<V>) {
  const { client, theme } = useCabinet();
  const [innerPath, setInnerPath] = useState(root);
  const wanted = path ?? innerPath;
  const current = isWithin(wanted, root) ? wanted : root;

  const [view, setView] = useState(initialView);
  const [searchInput, setSearchInput] = useState('');
  const search = useDebounced(searchInput.trim(), 250);
  const { listing, loading, error, refresh } = useFolder(current, { search });
  const fresh = listing?.folder.path === current ? listing : null;

  const selection = useSelection(selectable);
  const toasts = useToasts();
  const uploads = useUpload(current, { onSettled: refresh });
  const [renaming, setRenaming] = useState<string | null>(null);
  const [menu, setMenu] = useState<Menu | null>(null);
  const [deleting, setDeleting] = useState<Item[] | null>(null);
  const [previewing, setPreviewing] = useState<EntryData | null>(null);
  const [dropTarget, setDropTarget] = useState<string | null>(null);
  const dragged = useRef<Item[]>([]);
  const content = useRef<HTMLDivElement>(null);

  const items = useMemo(() => (fresh ? [...fresh.folders.map(folderItem), ...fresh.entries.map(entryItem)] : []), [fresh]);
  const accepted = (item: Item) => item.type === 'folder' || !accept?.length || accept.includes(item.entry.kind);
  const canSelect = (item: Item) => selectable !== 'none' && accepted(item);
  const order = items.filter(canSelect).map((item) => item.key);
  const selectedItems = items.filter((item) => selection.isSelected(item.key));

  const selectedEntries = useMemo(
    () => items.flatMap((item) => (item.type === 'entry' && selection.keys.includes(item.key) ? [item.entry] : [])),
    [items, selection.keys],
  );
  const reportSelection = useLatest(onSelectionChange);
  useEffect(() => {
    reportSelection.current?.(selectedEntries);
  }, [selectedEntries, reportSelection]);

  const { clear: clearSelection } = selection;
  useEffect(() => {
    clearSelection();
    setRenaming(null);
  }, [current, clearSelection]);

  const { push: toast } = toasts;
  useEffect(() => {
    if (error && listing?.folder.path === current) toast(error.message);
  }, [error, listing, current, toast]);

  const navigate = useCallback(
    (next: string) => {
      if (!isWithin(next, root)) return;
      if (path === undefined) setInnerPath(next);
      onPathChange?.(next);
      setSearchInput('');
    },
    [root, path, onPathChange],
  );

  const attempt: Attempt = async (action) => {
    try {
      return await action();
    } catch (error) {
      toast(asCabinetError(error).message);
      return undefined;
    } finally {
      refresh();
    }
  };
  const actions = browserActions(client, attempt);

  async function createFolder() {
    const created = await actions.createFolder(current, fresh?.folders ?? []);
    if (created) setRenaming(`folder:${created.path}`);
  }

  async function remove(targets: Item[]) {
    setDeleting(null);
    if (await actions.remove(targets)) selection.clear();
  }

  const addLink = async (url: string) => (await actions.addLink(current, url)) !== undefined;

  function open(item: Item) {
    if (item.type === 'folder') navigate(item.folder.path);
    else if (onOpen) onOpen(item.entry);
    else setPreviewing(item.entry);
  }

  function askDelete(item: Item) {
    const targets = selection.isSelected(item.key) ? selectedItems.filter(isEditable) : [item];
    if (targets.length > 0) setDeleting(targets);
  }

  function showMenu(item: Item, x: number, y: number) {
    if (canSelect(item) && !selection.isSelected(item.key)) selection.select(item.key, order);
    setMenu({ item, x: Math.min(x, window.innerWidth - 200), y: Math.min(y, window.innerHeight - 180) });
  }

  function closeMenu() {
    if (menu) itemElement(content.current, menu.item.key)?.focus();
    setMenu(null);
  }

  function menuActions(item: Item): MenuAction[] {
    const editable = isEditable(item);
    const download = item.type === 'entry' ? item.entry.download_url : null;
    return [
      { label: 'Open', onSelect: () => open(item) },
      ...(editable ? [{ label: 'Rename', onSelect: () => setRenaming(item.key) }] : []),
      ...(download ? [{ label: 'Download', href: download, download: itemName(item) }] : []),
      ...(editable ? [{ label: 'Delete', danger: true, onSelect: () => askDelete(item) }] : []),
    ];
  }

  function dropHandlers(folder: string) {
    return {
      onDragOver(event: DragEvent<HTMLElement>) {
        const files = hasFiles(event);
        if (!files && (dragged.current.length === 0 || folder === current)) return;
        event.preventDefault();
        event.stopPropagation();
        event.dataTransfer.dropEffect = files ? 'copy' : 'move';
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
        if (files.length > 0) void uploads.upload(files, folder);
        else void actions.move(dragged.current, folder);
        dragged.current = [];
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
    } else if (event.key === 'F2' && isEditable(item)) {
      event.preventDefault();
      setRenaming(item.key);
    } else if ((event.key === 'Delete' || event.key === 'Backspace') && isEditable(item)) {
      event.preventDefault();
      askDelete(item);
    }
  }

  function itemEvents(item: Item): HTMLAttributes<HTMLDivElement> {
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
        const group = selection.isSelected(item.key) ? selectedItems : [item];
        dragged.current = group.filter(isEditable);
        if (dragged.current.length === 0) return event.preventDefault();
        event.dataTransfer.effectAllowed = 'move';
        event.dataTransfer.setData('text/plain', dragged.current.map(itemName).join('\n'));
      },
      onDragEnd() {
        dragged.current = [];
        setDropTarget(null);
      },
      ...(item.type === 'folder' ? dropHandlers(item.folder.path) : {}),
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
    if (isTextField(event.target)) return;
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
  const hint = fresh ? rulesHint(fresh.rules) : '';
  const details = selectedItems.length === 1 && selectedItems[0]?.type === 'entry' ? selectedItems[0].entry : null;

  function body() {
    if (!fresh && error && !loading) {
      return (
        <div className="cab-state">
          <p>{error.message}</p>
          <button type="button" className="cab-button" onClick={refresh}>
            Try again
          </button>
        </div>
      );
    }
    if (!fresh) {
      return Array.from({ length: 8 }, (_, index) => <div key={index} className="cab-skeleton" aria-hidden="true" />);
    }
    if (items.length === 0) {
      return (
        <div className="cab-state">
          <p>{search ? `Nothing here matches “${search}”.` : 'This folder is empty.'}</p>
          {!search && <p className="cab-muted">Drop files here, paste a link, or use Upload.</p>}
        </div>
      );
    }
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
          if (name !== null) void actions.rename(item, name);
        }}
      />
    ));
  }

  return (
    <div className={['cab-root cab-browser', className].filter(Boolean).join(' ')} data-theme={theme} style={{ height }} onPaste={onPaste}>
      <Breadcrumbs crumbs={crumbs} dropTarget={dropTarget} onNavigate={navigate} dropHandlers={dropHandlers} />
      <Toolbar
        rules={fresh?.rules ?? null}
        search={searchInput}
        view={view}
        onSearch={setSearchInput}
        onView={setView}
        onNewFolder={createFolder}
        onUpload={(files) => void uploads.upload(files)}
        onAddLink={addLink}
      />
      {hint && <p className="cab-hint">{hint}</p>}
      <div className="cab-body">
        <div
          ref={content}
          className="cab-content"
          role="listbox"
          aria-label={fresh?.folder.label || 'Files'}
          aria-multiselectable={selectable === 'multiple'}
          aria-busy={loading}
          tabIndex={-1}
          data-view={view}
          data-drop={dropTarget === current || undefined}
          onKeyDown={onContentKeyDown}
          onClick={(event) => event.target === event.currentTarget && selection.clear()}
          {...dropHandlers(current)}
        >
          {view === 'list' && fresh && items.length > 0 && <ListHeader />}
          {body()}
        </div>
        {details && selectable !== 'none' && <DetailsPanel entry={details} canOpen={(folder) => isWithin(folder, root)} onOpenFolder={navigate} />}
      </div>
      <UploadsTray uploads={uploads.uploads} onClear={uploads.clear} />
      <Toasts toasts={toasts.toasts} onDismiss={toasts.dismiss} />
      {menu && <ContextMenu x={menu.x} y={menu.y} label={itemName(menu.item)} actions={menuActions(menu.item)} onClose={closeMenu} />}
      <Modal
        open={deleting !== null}
        onClose={() => setDeleting(null)}
        title={deleting?.length === 1 && deleting[0] ? `Delete “${itemName(deleting[0])}”?` : `Delete ${deleting?.length ?? 0} items?`}
        footer={
          <>
            <button type="button" className="cab-button" data-autofocus onClick={() => setDeleting(null)}>
              Cancel
            </button>
            <button type="button" className="cab-button cab-button-danger" onClick={() => deleting && void remove(deleting)}>
              Delete
            </button>
          </>
        }
      >
        <p>{deleting?.some((item) => item.type === 'folder') ? 'Everything inside the folders is deleted too.' : 'You cannot undo this.'}</p>
      </Modal>
      <Modal
        open={previewing !== null}
        onClose={() => setPreviewing(null)}
        title={previewing?.name ?? ''}
        className="cab-preview-modal"
        footer={
          previewing?.download_url && (
            <a className="cab-button" href={previewing.download_url} download={previewing.name}>
              Download
            </a>
          )
        }
      >
        {previewing && <FilePreview entry={previewing} />}
      </Modal>
    </div>
  );
}

function ListHeader() {
  return (
    <div className="cab-list-header" aria-hidden="true">
      <span />
      <span>Name</span>
      <span>Kind</span>
      <span>Size</span>
      <span>Added</span>
    </div>
  );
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

function hasFiles(event: DragEvent): boolean {
  return Array.from(event.dataTransfer.types).includes('Files');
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
