import { type HTMLAttributes, type KeyboardEvent, type MouseEvent, useRef, useState } from 'react';
import { formatDate, humanSize, isPlayable, thumbnailOf } from '../format';
import { FolderIcon, KindIcon, LockedFolderIcon, MoreIcon, PlayIcon } from '../icons';
import type { EntryData } from '../types';
import { type Item, itemName } from './items';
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
  const name = itemName(item);
  return (
    <div
      className={`cab-item cab-${view === 'grid' ? 'tile' : 'row'}`}
      role="option"
      tabIndex={0}
      aria-selected={selected}
      aria-disabled={disabled || undefined}
      data-key={item.key}
      data-drop={dropping || undefined}
      title={name}
      {...events}
    >
      <div className="cab-thumb">
        {item.type === 'folder' ? <FolderGlyph editable={item.folder.editable} /> : <EntryThumb entry={item.entry} variant={thumbnail} />}
      </div>
      <div className="cab-name">{renaming ? <RenameInput name={item.type === 'folder' ? item.folder.name : name} onDone={onRename} /> : name}</div>
      {view === 'list' && <Columns item={item} />}
      <button type="button" className="cab-more cab-icon-button" tabIndex={-1} aria-label={`Actions for ${name}`} onClick={onMore}>
        <MoreIcon />
      </button>
    </div>
  );
}

function FolderGlyph({ editable }: { editable: boolean }) {
  return editable ? <FolderIcon className="cab-folder-icon" /> : <LockedFolderIcon className="cab-folder-icon" aria-label="Fixed folder" />;
}

function EntryThumb({ entry, variant }: { entry: EntryData; variant: string | undefined }) {
  const source = thumbnailOf(entry, variant);
  const [failed, setFailed] = useState<string | null>(null);
  return (
    <>
      {source && failed !== source ? (
        <img src={source} alt="" loading="lazy" decoding="async" draggable={false} onError={() => setFailed(source)} />
      ) : (
        <KindIcon kind={entry.kind} className="cab-kind-icon" />
      )}
      {isPlayable(entry) && (
        <span className="cab-play-badge" aria-hidden="true">
          <PlayIcon />
        </span>
      )}
    </>
  );
}

function Columns({ item }: { item: Item }) {
  if (item.type === 'folder') {
    return (
      <>
        <span className="cab-col cab-col-kind">Folder</span>
        <span className="cab-col cab-col-size" />
        <span className="cab-col cab-col-date" />
      </>
    );
  }
  const { entry } = item;
  return (
    <>
      <span className="cab-col cab-col-kind">{entry.kind}</span>
      <span className="cab-col cab-col-size">{entry.size === null ? '' : humanSize(entry.size)}</span>
      <span className="cab-col cab-col-date">{formatDate(entry.created_at)}</span>
    </>
  );
}

function RenameInput({ name, onDone }: { name: string; onDone: (name: string | null) => void }) {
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
      aria-label="New name"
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
