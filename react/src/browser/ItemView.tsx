import { type HTMLAttributes, type KeyboardEvent, type MouseEvent, useRef, useState } from 'react';
import { type ItemProps, useCustomization, useLabels } from '../customize';
import { formatDate, humanSize, isPlayable, thumbnailOf } from '../format';
import { Icon } from '../icons';
import type { FolderInfo } from '../types';
import { type Item, itemName } from './items';
import { SyncBadge } from './SyncBadge';
import type { View } from './Toolbar';

export interface ItemViewProps {
  item: Item;
  view: View;
  thumbnail: string | undefined;
  selected: boolean;
  disabled: boolean;
  renaming: boolean;
  dropping: boolean;
  /** Handlers and attributes for the item's element: clicks, keys, and dragging. */
  events: HTMLAttributes<HTMLDivElement>;
  onMore: (event: MouseEvent<HTMLButtonElement>) => void;
  onRename: (name: string | null) => void;
}

export function ItemView({ item, view, thumbnail, selected, disabled, renaming, dropping, events, onMore, onRename }: ItemViewProps) {
  const { components, slots } = useCustomization();
  const name = itemName(item);
  const Badge = slots.tileBadge;
  const Footer = slots.tileFooter;
  const props: ItemProps = {
    item,
    view,
    name,
    selected,
    disabled,
    dropping,
    thumbnail: imageOf(item, thumbnail),
    attributes: {
      role: 'option',
      tabIndex: 0,
      'aria-selected': selected,
      'aria-disabled': disabled || undefined,
      'data-key': item.key,
      title: name,
      ...events,
    },
    rename: renaming ? <RenameInput name={item.type === 'folder' ? item.folder.name : name} onDone={onRename} /> : null,
    badges: (
      <>
        {item.type === 'entry' && item.entry.sync && <SyncBadge state={item.entry.sync.state} />}
        {Badge && <Badge item={item} view={view} />}
      </>
    ),
    footer: Footer ? <Footer item={item} view={view} /> : null,
    onMore,
  };
  const Custom = view === 'grid' ? components.Tile : components.Row;
  return Custom ? <Custom {...props} /> : <DefaultItem {...props} />;
}

function DefaultItem({ item, view, name, dropping, thumbnail, attributes, rename, badges, footer, onMore }: ItemProps) {
  const labels = useLabels();
  return (
    <div className={`cab-item cab-${view === 'grid' ? 'tile' : 'row'}`} data-type={item.type} data-drop={dropping || undefined} {...attributes}>
      <div className="cab-thumb">
        {item.type === 'folder' ? <FolderGlyph folder={item.folder} /> : <Thumb item={item} source={thumbnail} />}
        <span className="cab-badges">{badges}</span>
      </div>
      <div className="cab-name">{rename ?? name}</div>
      {view === 'list' && <Columns item={item} />}
      {footer && <div className="cab-tile-footer">{footer}</div>}
      <button type="button" className="cab-more cab-icon-button" tabIndex={-1} aria-label={labels.actionsFor(name)} onClick={onMore}>
        <Icon name="more" />
      </button>
    </div>
  );
}

function imageOf(item: Item, variant: string | undefined): string | null {
  if (item.type === 'entry') return thumbnailOf(item.entry, variant);
  if (item.type === 'remote') return item.remote.thumbnail_url;
  return null;
}

function FolderGlyph({ folder }: { folder: FolderInfo }) {
  const labels = useLabels();
  if (folder.kind === 'mount') return <span className="cab-folder-icon" title={labels.mountFolder}><Icon name="mount" /></span>;
  if (folder.kind === 'feed') return <span className="cab-folder-icon" title={labels.feedFolder}><Icon name="feed" /></span>;
  if (folder.editable) return <span className="cab-folder-icon"><Icon name="folder" /></span>;
  return (
    <span className="cab-folder-icon" role="img" aria-label={labels.fixedFolder}>
      <Icon name="locked-folder" />
    </span>
  );
}

function Thumb({ item, source }: { item: Exclude<Item, { type: 'folder' }>; source: string | null }) {
  const [failed, setFailed] = useState<string | null>(null);
  const kind = item.type === 'entry' ? item.entry.kind : item.remote.kind;
  return (
    <>
      {source && failed !== source ? (
        <img src={source} alt="" loading="lazy" decoding="async" draggable={false} onError={() => setFailed(source)} />
      ) : (
        <span className="cab-kind-icon">
          <Icon name={kind} />
        </span>
      )}
      {item.type === 'entry' && isPlayable(item.entry) && (
        <span className="cab-play-badge" aria-hidden="true">
          <Icon name="play" />
        </span>
      )}
      {item.type === 'remote' && (
        <span className="cab-remote-badge" aria-hidden="true">
          <Icon name="cloud" />
        </span>
      )}
    </>
  );
}

function Columns({ item }: { item: Item }) {
  const labels = useLabels();
  switch (item.type) {
    case 'folder':
      return (
        <>
          <span className="cab-col cab-col-kind">{labels.folder}</span>
          <span className="cab-col cab-col-size" />
          <span className="cab-col cab-col-date" />
        </>
      );
    case 'entry':
      return (
        <>
          <span className="cab-col cab-col-kind">{labels.kindName(item.entry.kind)}</span>
          <span className="cab-col cab-col-size">{item.entry.size === null ? '' : humanSize(item.entry.size)}</span>
          <span className="cab-col cab-col-date">{formatDate(item.entry.created_at)}</span>
        </>
      );
    case 'remote':
      return (
        <>
          <span className="cab-col cab-col-kind">{labels.kindName(item.remote.kind)}</span>
          <span className="cab-col cab-col-size">{item.remote.size === null ? '' : humanSize(item.remote.size)}</span>
          <span className="cab-col cab-col-date">{item.remote.modified ? formatDate(item.remote.modified) : ''}</span>
        </>
      );
  }
}

function RenameInput({ name, onDone }: { name: string; onDone: (name: string | null) => void }) {
  const labels = useLabels();
  const done = useRef(false);

  function finish(value: string | null) {
    if (done.current) return;
    done.current = true;
    onDone(value === null || value.trim() === '' || value.trim() === name ? null : value.trim());
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    event.stopPropagation();
    if (event.key === 'Enter') finish(event.currentTarget.value);
    if (event.key === 'Escape') finish(null);
  }

  return (
    <input
      className="cab-rename"
      aria-label={labels.newName}
      defaultValue={name}
      autoFocus
      onFocus={(event) => selectStem(event.currentTarget)}
      onKeyDown={onKeyDown}
      onBlur={(event) => finish(event.currentTarget.value)}
      onClick={(event) => event.stopPropagation()}
      onDoubleClick={(event) => event.stopPropagation()}
    />
  );
}

/** Selects the name without its extension, so typing keeps `.pdf`. */
function selectStem(input: HTMLInputElement) {
  const dot = input.value.lastIndexOf('.');
  input.setSelectionRange(0, dot > 0 ? dot : input.value.length);
}
