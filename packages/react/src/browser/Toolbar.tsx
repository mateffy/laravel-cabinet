import { type FormEvent, useRef, useState } from 'react';
import { acceptAttribute, acceptsLinks, acceptsUploads } from '../format';
import { GridIcon, LinkIcon, ListIcon, NewFolderIcon, SearchIcon, UploadIcon } from '../icons';
import type { Rules } from '../types';

export type View = 'grid' | 'list';

export interface ToolbarProps {
  rules: Rules | null;
  search: string;
  view: View;
  onSearch: (search: string) => void;
  onView: (view: View) => void;
  onNewFolder: () => void;
  onUpload: (files: File[]) => void;
  /** Resolves to whether the link was added. */
  onAddLink: (url: string) => Promise<boolean>;
}

export function Toolbar({ rules, search, view, onSearch, onView, onNewFolder, onUpload, onAddLink }: ToolbarProps) {
  const fileInput = useRef<HTMLInputElement>(null);
  const [linking, setLinking] = useState(false);

  return (
    <div className="cab-toolbar">
      <div className="cab-toolbar-actions">
        <button type="button" className="cab-button" onClick={onNewFolder}>
          <NewFolderIcon /> New folder
        </button>
        {(!rules || acceptsUploads(rules)) && (
          <>
            <button type="button" className="cab-button" onClick={() => fileInput.current?.click()}>
              <UploadIcon /> Upload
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
        {(!rules || acceptsLinks(rules)) && (
          <button type="button" className="cab-button" aria-expanded={linking} onClick={() => setLinking(!linking)}>
            <LinkIcon /> Add link
          </button>
        )}
      </div>
      <div className="cab-toolbar-end">
        <label className="cab-search">
          <SearchIcon />
          <input type="search" placeholder="Search" aria-label="Search this folder" value={search} onChange={(event) => onSearch(event.currentTarget.value)} />
        </label>
        <div className="cab-segmented" role="group" aria-label="View">
          <button type="button" className="cab-icon-button" aria-pressed={view === 'grid'} aria-label="Grid" onClick={() => onView('grid')}>
            <GridIcon />
          </button>
          <button type="button" className="cab-icon-button" aria-pressed={view === 'list'} aria-label="List" onClick={() => onView('list')}>
            <ListIcon />
          </button>
        </div>
      </div>
      {linking && <LinkField onAdd={onAddLink} onClose={() => setLinking(false)} />}
    </div>
  );
}

function LinkField({ onAdd, onClose }: { onAdd: (url: string) => Promise<boolean>; onClose: () => void }) {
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
        placeholder="Paste a URL or a URI"
        aria-label="Link to add"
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
        Add
      </button>
      <button type="button" className="cab-button" onClick={onClose}>
        Cancel
      </button>
    </form>
  );
}
