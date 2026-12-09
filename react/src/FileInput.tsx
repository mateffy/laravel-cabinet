import { type KeyboardEvent, useId, useRef, useState } from 'react';
import { useCabinet } from './context';
import { type Customization, CustomizationScope, useCustomization } from './customize';
import { FilePicker } from './FilePicker';
import { thumbnailOf } from './format';
import { Icon } from './icons';
import type { EntryData, Kind } from './types';

export interface FileInputProps<V extends string = string> extends Customization {
  value: EntryData[];
  onChange: (entries: EntryData[]) => void;
  root?: string;
  accept?: Kind[];
  max?: number;
  /** Renders a hidden `name[]` input per entry ID, for plain form posts. */
  name?: string;
  label?: string;
  thumbnail?: V;
  disabled?: boolean;
  className?: string;
}

/**
 * A form field holding a list of entries, such as the entries of a reference role. Drag the cards,
 * or press Alt and an arrow key, to reorder. Remote files that the user picks become entries first.
 */
export function FileInput<V extends string = string>({
  value,
  onChange,
  root,
  accept,
  max,
  name,
  label,
  thumbnail,
  disabled,
  className,
  ...customization
}: FileInputProps<V>) {
  const { theme } = useCabinet();
  const custom = useCustomization(customization);
  const { labels } = custom;
  const Footer = custom.slots.inputFooter;
  const labelId = useId();
  const [picking, setPicking] = useState(false);
  const dragging = useRef<number | null>(null);
  const full = max !== undefined && max !== 1 && value.length >= max;

  function add(picked: EntryData[]) {
    if (max === 1) return onChange(picked.slice(0, 1));
    const added = picked.filter((entry) => !value.some((existing) => existing.id === entry.id));
    onChange([...value, ...added].slice(0, max ?? Number.POSITIVE_INFINITY));
  }

  function move(from: number, to: number) {
    if (to < 0 || to >= value.length || from === to) return;
    const next = [...value];
    const [moved] = next.splice(from, 1);
    if (moved) next.splice(to, 0, moved);
    onChange(next);
  }

  function onCardKeyDown(event: KeyboardEvent<HTMLLIElement>, index: number) {
    if (!event.altKey) return;
    const step = { ArrowUp: -1, ArrowLeft: -1, ArrowDown: 1, ArrowRight: 1 }[event.key];
    if (step === undefined) return;
    event.preventDefault();
    move(index, index + step);
  }

  return (
    <CustomizationScope value={custom}>
    <div className={['cab-root cab-input', className].filter(Boolean).join(' ')} data-theme={theme} role="group" aria-labelledby={label ? labelId : undefined}>
      {label && (
        <span id={labelId} className="cab-input-label">
          {label}
        </span>
      )}
      {value.length > 0 && (
        <ul className="cab-cards">
          {value.map((entry, index) => (
            <li
              key={entry.id}
              className="cab-card"
              tabIndex={0}
              aria-label={entry.name}
              draggable={!disabled}
              onDragStart={(event) => {
                dragging.current = index;
                event.dataTransfer.effectAllowed = 'move';
                event.dataTransfer.setData('text/plain', entry.name);
              }}
              onDragOver={(event) => dragging.current !== null && event.preventDefault()}
              onDrop={(event) => {
                event.preventDefault();
                if (dragging.current !== null) move(dragging.current, index);
                dragging.current = null;
              }}
              onDragEnd={() => {
                dragging.current = null;
              }}
              onKeyDown={(event) => onCardKeyDown(event, index)}
            >
              {value.length > 1 && <span className="cab-card-handle"><Icon name="drag" /></span>}
              <CardThumb entry={entry} variant={thumbnail} />
              <span className="cab-card-name">{entry.name}</span>
              {name && <input type="hidden" name={`${name}[]`} value={entry.id} />}
              <button
                type="button"
                className="cab-icon-button"
                disabled={disabled}
                aria-label={labels.remove(entry.name)}
                onClick={() => onChange(value.filter((item) => item.id !== entry.id))}
              >
                <Icon name="close" />
              </button>
            </li>
          ))}
        </ul>
      )}
      <button type="button" className="cab-button" disabled={disabled || full} onClick={() => setPicking(true)}>
        {max === 1 && value.length > 0 ? labels.replaceFile : labels.chooseFiles}
      </button>
      {Footer && <Footer value={value} onChange={onChange} disabled={disabled ?? false} />}
      <FilePicker
        open={picking}
        onClose={() => setPicking(false)}
        onPick={add}
        root={root}
        accept={accept}
        max={max === undefined || max === 1 ? max : max - value.length}
        thumbnail={thumbnail}
      />
    </div>
    </CustomizationScope>
  );
}

function CardThumb({ entry, variant }: { entry: EntryData; variant: string | undefined }) {
  const source = thumbnailOf(entry, variant);
  return (
    <span className="cab-card-thumb">{source ? <img src={source} alt="" loading="lazy" draggable={false} /> : <Icon name={entry.kind} />}</span>
  );
}
