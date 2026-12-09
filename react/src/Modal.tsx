import { type KeyboardEvent, type ReactNode, useEffect, useId, useRef } from 'react';
import { createPortal } from 'react-dom';
import { useOptionalCabinet } from './context';
import { useLabels } from './customize';
import { Icon } from './icons';

export interface ModalProps {
  open: boolean;
  onClose: () => void;
  title: string;
  children: ReactNode;
  footer?: ReactNode;
  className?: string;
}

const focusable = 'a[href], button:not([disabled]), input:not([disabled]), select, textarea, iframe, [tabindex]:not([tabindex="-1"])';

/** A modal dialog. Escape closes it, Tab stays inside it, and focus returns where it was. */
export function Modal({ open, onClose, title, children, footer, className }: ModalProps) {
  const theme = useOptionalCabinet()?.theme ?? 'light';
  const labels = useLabels();
  const titleId = useId();
  const dialog = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const previous = document.activeElement as HTMLElement | null;
    const first = dialog.current?.querySelector<HTMLElement>('[data-autofocus]') ?? dialog.current;
    first?.focus();
    return () => previous?.focus();
  }, [open]);

  if (!open) return null;

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (event.key === 'Escape') {
      event.stopPropagation();
      onClose();
    } else if (event.key === 'Tab') {
      event.stopPropagation();
      trapTab(event, dialog.current);
    }
  }

  return createPortal(
    <div className="cab-root cab-modal-backdrop" data-theme={theme} onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <div
        ref={dialog}
        className={['cab-modal', className].filter(Boolean).join(' ')}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        onKeyDown={onKeyDown}
      >
        <header className="cab-modal-header">
          <h2 id={titleId} className="cab-modal-title">
            {title}
          </h2>
          <button type="button" className="cab-icon-button" onClick={onClose} aria-label={labels.close}>
            <Icon name="close" />
          </button>
        </header>
        <div className="cab-modal-body">{children}</div>
        {footer && <footer className="cab-modal-footer">{footer}</footer>}
      </div>
    </div>,
    document.body,
  );
}

function trapTab(event: KeyboardEvent, container: HTMLElement | null) {
  const elements = Array.from(container?.querySelectorAll<HTMLElement>(focusable) ?? []);
  const first = elements[0];
  const last = elements[elements.length - 1];
  if (!first || !last) return;
  const active = document.activeElement;
  if (event.shiftKey && (active === first || active === container)) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && active === last) {
    event.preventDefault();
    first.focus();
  }
}
