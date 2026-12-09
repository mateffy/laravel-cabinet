import type { DragEvent } from 'react';
import type { Breadcrumb } from '../types';

export interface BreadcrumbsProps {
  crumbs: Breadcrumb[];
  dropTarget: string | null;
  onNavigate: (path: string) => void;
  dropHandlers: (path: string) => {
    onDragOver: (event: DragEvent<HTMLElement>) => void;
    onDragLeave: () => void;
    onDrop: (event: DragEvent<HTMLElement>) => void;
  };
}

export function Breadcrumbs({ crumbs, dropTarget, onNavigate, dropHandlers }: BreadcrumbsProps) {
  return (
    <nav className="cab-breadcrumbs" aria-label="Folder path">
      <ol>
        {crumbs.map((crumb, index) => {
          const current = index === crumbs.length - 1;
          return (
            <li key={crumb.path}>
              <button
                type="button"
                className="cab-crumb"
                aria-current={current ? 'location' : undefined}
                data-drop={dropTarget === crumb.path || undefined}
                onClick={() => onNavigate(crumb.path)}
                {...(current ? {} : dropHandlers(crumb.path))}
              >
                {crumb.label || 'Files'}
              </button>
            </li>
          );
        })}
      </ol>
    </nav>
  );
}
