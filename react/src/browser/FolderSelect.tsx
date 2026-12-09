import { useId } from 'react';
import { useLabels } from '../customize';
import { useFolder } from '../hooks';
import { Icon } from '../icons';
import { isReadOnlyFolder, isWithin } from './items';

export interface FolderSelectProps {
  /** The chosen folder. The control shows its subfolders. */
  value: string;
  onChange: (path: string) => void;
  /** The highest folder that the user can choose. */
  root: string;
  label: string;
}

/** Chooses a folder like a save dialog: open folders with a click, go up with the path. */
export function FolderSelect({ value, onChange, root, label }: FolderSelectProps) {
  const labels = useLabels();
  const labelId = useId();
  const { listing } = useFolder(value);
  const fresh = listing?.folder.path === value ? listing : null;
  const crumbs = (fresh?.breadcrumbs ?? []).filter((crumb) => isWithin(crumb.path, root));
  const folders = (fresh?.folders ?? []).filter((folder) => !isReadOnlyFolder(folder));

  return (
    <div className="cab-folder-select" role="group" aria-labelledby={labelId}>
      <span id={labelId} className="cab-field-label">
        {label}
      </span>
      <nav className="cab-breadcrumbs" aria-label={labels.folderPath}>
        <ol>
          {crumbs.map((crumb, index) => (
            <li key={crumb.path}>
              <button type="button" className="cab-crumb" aria-current={index === crumbs.length - 1 ? 'location' : undefined} onClick={() => onChange(crumb.path)}>
                {crumb.label || labels.files}
              </button>
            </li>
          ))}
        </ol>
      </nav>
      <ul className="cab-folder-options">
        {fresh && folders.length === 0 && <li className="cab-muted">{labels.noFolders}</li>}
        {folders.map((folder) => (
          <li key={folder.path}>
            <button type="button" className="cab-folder-option" onClick={() => onChange(folder.path)}>
              <Icon name={folder.editable ? 'folder' : 'locked-folder'} />
              {folder.label}
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}
