import { useLabels } from '../customize';
import type { UploadItem } from '../hooks';
import { Icon } from '../icons';
import type { Labels } from '../labels';

export function UploadsTray({ uploads, onClear }: { uploads: UploadItem[]; onClear: () => void }) {
  const labels = useLabels();
  if (uploads.length === 0) return null;
  const finished = uploads.some((item) => item.status !== 'uploading');
  return (
    <section className="cab-uploads" aria-label={labels.uploads}>
      <header>
        <span>{labels.uploads}</span>
        {finished && (
          <button type="button" className="cab-link-button" onClick={onClear}>
            {labels.clear}
          </button>
        )}
      </header>
      <ul>
        {uploads.map((item) => (
          <li key={item.id} data-status={item.status}>
            <span className="cab-upload-name">{item.name}</span>
            {item.status === 'uploading' ? (
              <>
                <progress max={1} value={item.progress} aria-label={labels.uploading(item.name)} />
                <button type="button" className="cab-icon-button" onClick={item.cancel} aria-label={labels.cancelUpload(item.name)}>
                  <Icon name="close" />
                </button>
              </>
            ) : (
              <span className="cab-upload-status">{statusText(item, labels)}</span>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

function statusText(item: UploadItem, labels: Labels): string {
  switch (item.status) {
    case 'done':
      return labels.done;
    case 'canceled':
      return labels.canceled;
    default:
      return item.error ?? labels.failed;
  }
}
