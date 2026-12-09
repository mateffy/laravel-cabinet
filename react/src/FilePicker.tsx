import { useEffect, useState } from 'react';
import { FileBrowser } from './FileBrowser';
import { Modal } from './Modal';
import type { EntryData, Kind } from './types';

export interface FilePickerProps<V extends string = string> {
  open: boolean;
  onClose: () => void;
  onPick: (entries: EntryData[]) => void;
  root?: string;
  /** The kinds that can be picked. Default: all. */
  accept?: Kind[];
  /** The most entries that can be picked. */
  max?: number;
  title?: string;
  thumbnail?: V;
}

/** A dialog to choose entries with a file browser. Double-clicking an entry picks it alone. */
export function FilePicker<V extends string = string>({ open, onClose, onPick, root, accept, max, title, thumbnail }: FilePickerProps<V>) {
  const [selected, setSelected] = useState<EntryData[]>([]);
  useEffect(() => {
    if (open) setSelected([]);
  }, [open]);

  const valid = selected.length > 0 && (max === undefined || selected.length <= max);
  const accepts = (entry: EntryData) => !accept?.length || accept.includes(entry.kind);

  function pick(entries: EntryData[]) {
    onPick(entries);
    onClose();
  }

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={title ?? (max === 1 ? 'Choose a file' : 'Choose files')}
      className="cab-picker"
      footer={
        <>
          <span className="cab-muted cab-picker-count">
            {selected.length} selected{max !== undefined && max > 1 ? ` · up to ${max}` : ''}
          </span>
          <button type="button" className="cab-button" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="cab-button cab-button-primary" disabled={!valid} onClick={() => pick(selected)}>
            Pick
          </button>
        </>
      }
    >
      <FileBrowser
        root={root}
        accept={accept}
        thumbnail={thumbnail}
        selectable={max === 1 ? 'single' : 'multiple'}
        onSelectionChange={setSelected}
        onOpen={(entry) => accepts(entry) && pick([entry])}
        height="min(70vh, 640px)"
      />
    </Modal>
  );
}
