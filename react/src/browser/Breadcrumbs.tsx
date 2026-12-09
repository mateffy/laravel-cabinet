import type { DragEvent } from 'react';
import { useLabels } from '../customize';
import type { Breadcrumb } from '../types';

export interface DropHandlers {
  onDragOver: (event: DragEvent<HTMLElement>) => void;
  onDragLeave: () => void;
  onDrop: (event: DragEvent<HTMLElement>) => void;
}

export interface BreadcrumbsProps {
  crumbs: Breadcrumb[];
  dropTarget: string | null;
  onNavigate: (path: string) => void;
  dropHandlers: (path: string) => DropHandlers;
}

export function Breadcrumbs({ crumbs, dropTarget, onNavigate, dropHandlers }: BreadcrumbsProps) {
  const labels = useLabels();
  return (
    <nav className="cab-breadcrumbs" aria-label={labels.folderPath}>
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
                {crumb.label || labels.files}
              </button>
            </li>
          );
        })}
      </ol>
    </nav>
  );
}
