import type { UploadItem } from '../hooks';
import { CloseIcon } from '../icons';

export function UploadsTray({ uploads, onClear }: { uploads: UploadItem[]; onClear: () => void }) {
  if (uploads.length === 0) return null;
  const finished = uploads.some((item) => item.status !== 'uploading');
  return (
    <section className="cab-uploads" aria-label="Uploads">
      <header>
        <span>Uploads</span>
        {finished && (
          <button type="button" className="cab-link-button" onClick={onClear}>
            Clear
          </button>
        )}
      </header>
      <ul>
        {uploads.map((item) => (
          <li key={item.id} data-status={item.status}>
            <span className="cab-upload-name">{item.name}</span>
            {item.status === 'uploading' ? (
              <>
                <progress max={1} value={item.progress} aria-label={`Uploading ${item.name}`} />
                <button type="button" className="cab-icon-button" onClick={item.cancel} aria-label={`Cancel ${item.name}`}>
                  <CloseIcon />
                </button>
              </>
            ) : (
              <span className="cab-upload-status">{statusText(item)}</span>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

function statusText(item: UploadItem): string {
  switch (item.status) {
    case 'done':
      return 'Done';
    case 'canceled':
      return 'Canceled';
    default:
      return item.error ?? 'Failed';
  }
}
