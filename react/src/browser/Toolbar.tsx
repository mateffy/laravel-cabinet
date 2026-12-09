import { type FormEvent, type ReactNode, useRef, useState } from 'react';
import { useLabels, type View } from '../customize';
import { acceptAttribute, acceptsLinks, acceptsUploads } from '../format';
import { Icon } from '../icons';
import type { Rules } from '../types';

export type { View } from '../customize';

export interface ToolbarProps {
  rules: Rules | null;
  /** Mounts and feeds: no new folders, uploads, or links. */
  readOnly: boolean;
  search: string;
  view: View;
  start?: ReactNode;
  end?: ReactNode;
  onSearch: (search: string) => void;
  onView: (view: View) => void;
  onNewFolder: () => void;
  onUpload: (files: File[]) => void;
  /** Resolves to whether the link was added. */
  onAddLink: (url: string) => Promise<boolean>;
}

export function Toolbar({ rules, readOnly, search, view, start, end, onSearch, onView, onNewFolder, onUpload, onAddLink }: ToolbarProps) {
  const labels = useLabels();
  const fileInput = useRef<HTMLInputElement>(null);
  const [linking, setLinking] = useState(false);

  return (
    <div className="cab-toolbar">
      <div className="cab-toolbar-actions">
        {start}
        {!readOnly && (
          <button type="button" className="cab-button" onClick={onNewFolder}>
            <Icon name="new-folder" /> {labels.newFolder}
          </button>
        )}
        {!readOnly && (!rules || acceptsUploads(rules)) && (
          <>
            <button type="button" className="cab-button" onClick={() => fileInput.current?.click()}>
              <Icon name="upload" /> {labels.upload}
            </button>
            <input
              ref={fileInput}
              type="file"
              multiple={!rules?.single}
              accept={rules ? acceptAttribute(rules.accepts) : undefined}
              hidden
              onChange={(event) => {
                onUpload(Array.from(event.currentTarget.files ?? []));
                event.currentTarget.value = '';
              }}
            />
          </>
        )}
        {!readOnly && (!rules || acceptsLinks(rules)) && (
          <button type="button" className="cab-button" aria-expanded={linking} onClick={() => setLinking(!linking)}>
            <Icon name="link" /> {labels.addLink}
          </button>
        )}
      </div>
      <div className="cab-toolbar-end">
        {end}
        <label className="cab-search">
          <Icon name="search" />
          <input type="search" placeholder={labels.search} aria-label={labels.searchLabel} value={search} onChange={(event) => onSearch(event.currentTarget.value)} />
        </label>
        <div className="cab-segmented" role="group" aria-label={labels.view}>
          <button type="button" className="cab-icon-button" aria-pressed={view === 'grid'} aria-label={labels.grid} onClick={() => onView('grid')}>
            <Icon name="grid" />
          </button>
          <button type="button" className="cab-icon-button" aria-pressed={view === 'list'} aria-label={labels.list} onClick={() => onView('list')}>
            <Icon name="list" />
          </button>
        </div>
      </div>
      {linking && !readOnly && <LinkField onAdd={onAddLink} onClose={() => setLinking(false)} />}
    </div>
  );
}

function LinkField({ onAdd, onClose }: { onAdd: (url: string) => Promise<boolean>; onClose: () => void }) {
  const labels = useLabels();
  const [url, setUrl] = useState('');
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!url.trim()) return;
    setBusy(true);
    const added = await onAdd(url.trim());
    setBusy(false);
    if (added) onClose();
  }

  return (
    <form className="cab-link-field" onSubmit={submit}>
      <input
        type="text"
        inputMode="url"
        placeholder={labels.linkPlaceholder}
        aria-label={labels.linkLabel}
        value={url}
        autoFocus
        onChange={(event) => setUrl(event.currentTarget.value)}
        onKeyDown={(event) => {
          if (event.key !== 'Escape') return;
          event.stopPropagation();
          onClose();
        }}
      />
      <button type="submit" className="cab-button cab-button-primary" disabled={busy || !url.trim()}>
        {labels.add}
      </button>
      <button type="button" className="cab-button" onClick={onClose}>
        {labels.cancel}
      </button>
    </form>
  );
}
