import { useOptionalCabinet } from './context';
import { safeHref } from './format';
import { DownloadIcon, KindIcon, LinkIcon } from './icons';
import type { EntryData } from './types';

export interface FilePreviewProps {
  entry: EntryData;
  className?: string;
}

/** Shows an entry: the image, a player, the PDF, the source's embed, or its icon. */
export function FilePreview({ entry, className }: FilePreviewProps) {
  const previews = useOptionalCabinet()?.previews;
  const Custom = previews?.[entry.source];
  return (
    <div className={['cab-preview', `cab-preview-${entry.preview.type}`, className].filter(Boolean).join(' ')}>
      {Custom ? <Custom entry={entry} /> : <Builtin entry={entry} />}
    </div>
  );
}

function Builtin({ entry }: { entry: EntryData }) {
  const { preview } = entry;
  switch (preview.type) {
    case 'image':
      return <img className="cab-preview-image" src={preview.url} alt={entry.name} />;
    case 'video':
      return (
        <video className="cab-preview-media" controls preload="metadata">
          <source src={preview.url} type={preview.mime} />
        </video>
      );
    case 'audio':
      return (
        <audio className="cab-preview-audio" controls preload="metadata">
          <source src={preview.url} type={preview.mime} />
        </audio>
      );
    case 'pdf':
      return <iframe className="cab-preview-pdf" src={preview.url} title={entry.name} />;
    case 'embed':
      if (!preview.url.startsWith('https://')) return <NoPreview entry={entry} />;
      return (
        <iframe
          className="cab-preview-embed"
          src={preview.url}
          title={entry.info.title ?? entry.name}
          style={{ aspectRatio: String(preview.aspect ?? 16 / 9) }}
          allow="autoplay; fullscreen; picture-in-picture; encrypted-media"
          allowFullScreen
          referrerPolicy="strict-origin-when-cross-origin"
          sandbox="allow-scripts allow-same-origin allow-presentation"
        />
      );
    case 'link':
      return <LinkPreview entry={entry} url={preview.url} />;
    case 'none':
      return <NoPreview entry={entry} />;
  }
}

function LinkPreview({ entry, url }: { entry: EntryData; url: string }) {
  const { title, author, thumbnail } = entry.info;
  return (
    <a className="cab-preview-link" href={safeHref(url)} target="_blank" rel="noopener noreferrer">
      {thumbnail ? <img src={thumbnail} alt="" /> : <LinkIcon className="cab-preview-link-icon" />}
      <span className="cab-preview-link-text">
        <strong>{title ?? entry.name}</strong>
        {author && <span>{author}</span>}
        <span className="cab-preview-link-url">{url}</span>
      </span>
    </a>
  );
}

function NoPreview({ entry }: { entry: EntryData }) {
  return (
    <div className="cab-preview-none">
      <KindIcon kind={entry.kind} className="cab-preview-none-icon" />
      <span className="cab-preview-none-name">{entry.name}</span>
      {entry.download_url && (
        <a className="cab-button" href={entry.download_url} download={entry.name}>
          <DownloadIcon /> Download
        </a>
      )}
    </div>
  );
}
