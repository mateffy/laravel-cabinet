import { useEffect, useState } from 'react';
import { useCabinet } from './context';
import { type Customization, CustomizationScope, useCustomization } from './customize';
import { FileBrowser } from './FileBrowser';
import { asCabinetError } from './hooks';
import { Modal } from './Modal';
import type { EntryData, Kind, RemoteItemData } from './types';

export interface FilePickerProps<V extends string = string> extends Customization {
  open: boolean;
  onClose: () => void;
  /** Called with the picked entries. Picked remote files are entries by then. */
  onPick: (entries: EntryData[]) => void;
  root?: string;
  /** The kinds that can be picked. Default: all. */
  accept?: Kind[];
  /** The most entries that can be picked. */
  max?: number;
  title?: string;
  thumbnail?: V;
}

/**
 * A dialog to choose entries with a file browser. Double-clicking an entry picks it alone. Remote
 * files of a mount become entries through `POST /remote-entries` before `onPick` gets them.
 */
export function FilePicker<V extends string = string>({
  open,
  onClose,
  onPick,
  root,
  accept,
  max,
  title,
  thumbnail,
  actions,
  hideActions,
  slots,
  components,
  previews,
  on,
  labels: ownLabels,
}: FilePickerProps<V>) {
  const custom = useCustomization({ actions, hideActions, slots, components, previews, on, labels: ownLabels });
  const { labels } = custom;
  const { client } = useCabinet();
  const [selected, setSelected] = useState<EntryData[]>([]);
  const [remote, setRemote] = useState<RemoteItemData[]>([]);
  const [path, setPath] = useState(root ?? '');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setSelected([]);
    setRemote([]);
    setPath(root ?? '');
    setError(null);
  }, [open, root]);

  const count = selected.length + remote.length;
  const valid = count > 0 && (max === undefined || count <= max) && !busy;
  const accepts = (kind: Kind) => !accept?.length || accept.includes(kind);

  async function pick(entries: EntryData[], items: RemoteItemData[]) {
    setBusy(true);
    setError(null);
    try {
      const used = await Promise.all(items.map((item) => client.addRemote(item.connection, item.id, path)));
      onPick([...entries, ...used.map((stored) => stored.entry)]);
      if (used.length > 0) custom.on.added?.(used.map((stored) => stored.entry));
      onClose();
    } catch (failure) {
      const cabinetError = asCabinetError(failure);
      setError(cabinetError.message);
      custom.on.error?.(cabinetError);
    } finally {
      setBusy(false);
    }
  }

  const Footer = custom.slots.pickerFooter;

  return (
    <CustomizationScope value={custom}>
      <Modal
        open={open}
        onClose={onClose}
        title={title ?? (max === 1 ? labels.chooseFile : labels.chooseFiles)}
        className="cab-picker"
        footer={
          <>
            {Footer && <Footer entries={selected} remote={remote} close={onClose} />}
            {error ? (
              <span className="cab-field-error cab-picker-count" role="alert">
                {error}
              </span>
            ) : (
              <span className="cab-muted cab-picker-count">{labels.selected(count, max)}</span>
            )}
            <button type="button" className="cab-button" onClick={onClose}>
              {labels.cancel}
            </button>
            <button type="button" className="cab-button cab-button-primary" disabled={!valid} aria-busy={busy} onClick={() => void pick(selected, remote)}>
              {labels.pick}
            </button>
          </>
        }
      >
        <FileBrowser
          root={root}
          accept={accept}
          thumbnail={thumbnail}
          selectable={max === 1 ? 'single' : 'multiple'}
          onPathChange={setPath}
          onSelectionChange={(entries, items) => {
            setSelected(entries);
            setRemote(items);
          }}
          onOpen={(entry) => accepts(entry.kind) && void pick([entry], [])}
          onOpenRemote={(item) => accepts(item.kind) && void pick([], [item])}
          height="min(70vh, 640px)"
        />
      </Modal>
    </CustomizationScope>
  );
}
