import { type KeyboardEvent, useEffect, useRef } from 'react';

export interface MenuAction {
  label: string;
  onSelect?: () => void;
  /** Makes the action a download link. */
  href?: string;
  download?: string;
  danger?: boolean;
}

export interface ContextMenuProps {
  x: number;
  y: number;
  label: string;
  actions: MenuAction[];
  onClose: () => void;
}

export function ContextMenu({ x, y, label, actions, onClose }: ContextMenuProps) {
  const menu = useRef<HTMLDivElement>(null);

  useEffect(() => {
    menu.current?.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
    function onPointerDown(event: PointerEvent) {
      if (!menu.current?.contains(event.target as Node)) onClose();
    }
    document.addEventListener('pointerdown', onPointerDown);
    window.addEventListener('blur', onClose);
    window.addEventListener('resize', onClose);
    return () => {
      document.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('blur', onClose);
      window.removeEventListener('resize', onClose);
    };
  }, [onClose]);

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    event.stopPropagation();
    if (event.key === 'Escape' || event.key === 'Tab') {
      event.preventDefault();
      onClose();
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      moveFocus(menu.current, event.key === 'ArrowDown' ? 1 : -1);
    }
  }

  return (
    <div ref={menu} className="cab-menu" role="menu" aria-label={label} style={{ left: x, top: y }} onKeyDown={onKeyDown}>
      {actions.map((action) => {
        const className = action.danger ? 'cab-menu-item cab-danger' : 'cab-menu-item';
        return action.href ? (
          <a key={action.label} role="menuitem" className={className} href={action.href} download={action.download} onClick={onClose}>
            {action.label}
          </a>
        ) : (
          <button
            key={action.label}
            type="button"
            role="menuitem"
            className={className}
            onClick={() => {
              onClose();
              action.onSelect?.();
            }}
          >
            {action.label}
          </button>
        );
      })}
    </div>
  );
}

function moveFocus(menu: HTMLElement | null, step: number) {
  const items = Array.from(menu?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? []);
  const index = items.indexOf(document.activeElement as HTMLElement);
  items[(index + step + items.length) % items.length]?.focus();
}
