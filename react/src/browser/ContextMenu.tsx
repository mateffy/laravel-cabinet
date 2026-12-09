import { Fragment, type KeyboardEvent, useEffect, useRef } from 'react';
import { Icon } from '../icons';

export interface MenuAction {
  /** The action name. `hideActions` uses it. */
  name: string;
  label: string;
  icon?: string | null;
  /** Actions of one group stay together. A line separates the groups. */
  group?: string;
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
    } else if (event.key === 'Home' || event.key === 'End') {
      event.preventDefault();
      const items = menuItems(menu.current);
      items[event.key === 'Home' ? 0 : items.length - 1]?.focus();
    }
  }

  return (
    <div ref={menu} className="cab-menu" role="menu" aria-label={label} style={{ left: x, top: y }} onKeyDown={onKeyDown}>
      {grouped(actions).map((group, index) => (
        <Fragment key={group.name}>
          {index > 0 && <div role="separator" className="cab-menu-separator" />}
          {group.actions.map((action) => {
            const className = action.danger ? 'cab-menu-item cab-danger' : 'cab-menu-item';
            const content = (
              <>
                <span className="cab-menu-icon">{action.icon && <Icon name={action.icon} />}</span>
                {action.label}
              </>
            );
            return action.href ? (
              <a key={action.name} role="menuitem" className={className} href={action.href} download={action.download} onClick={onClose}>
                {content}
              </a>
            ) : (
              <button
                key={action.name}
                type="button"
                role="menuitem"
                className={className}
                onClick={() => {
                  onClose();
                  action.onSelect?.();
                }}
              >
                {content}
              </button>
            );
          })}
        </Fragment>
      ))}
    </div>
  );
}

/** Groups in the order of their first action. */
function grouped(actions: MenuAction[]): { name: string; actions: MenuAction[] }[] {
  const groups = new Map<string, MenuAction[]>();
  for (const action of actions) {
    const name = action.group ?? '';
    groups.set(name, [...(groups.get(name) ?? []), action]);
  }
  return Array.from(groups, ([name, actions]) => ({ name, actions }));
}

function menuItems(menu: HTMLElement | null): HTMLElement[] {
  return Array.from(menu?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? []);
}

function moveFocus(menu: HTMLElement | null, step: number) {
  const items = menuItems(menu);
  const index = items.indexOf(document.activeElement as HTMLElement);
  items[(index + step + items.length) % items.length]?.focus();
}
