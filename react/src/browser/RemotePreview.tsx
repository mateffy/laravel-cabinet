import { useLabels } from '../customize';
import { formatDate, humanSize, safeHref } from '../format';
import { Icon } from '../icons';
import type { RemoteItemData } from '../types';

/** A remote file before it is used: the provider's thumbnail, and a link to the original. */
export function RemotePreview({ item }: { item: RemoteItemData }) {
  const labels = useLabels();
  const facts = [labels.kindName(item.kind), item.size === null ? null : humanSize(item.size), item.modified ? formatDate(item.modified) : null];
  return (
    <div className="cab-preview cab-preview-remote">
      <div className="cab-preview-none">
        {item.thumbnail_url ? (
          <img className="cab-preview-image" src={item.thumbnail_url} alt={item.name} />
        ) : (
          <Icon name={item.kind} className="cab-preview-none-icon" />
        )}
        <span className="cab-preview-none-name">{item.name}</span>
        <span className="cab-muted">{facts.filter(Boolean).join(' · ')}</span>
        {item.web_url && (
          <a className="cab-button" href={safeHref(item.web_url)} target="_blank" rel="noopener noreferrer">
            <Icon name="external" /> {labels.openOnline}
          </a>
        )}
      </div>
    </div>
  );
}
