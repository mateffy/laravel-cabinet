import { useEffect, useState } from 'react';
import { useCabinet } from '../context';
import { FilePreview } from '../FilePreview';
import { formatDate, humanSize } from '../format';
import type { EntryData } from '../types';

export interface DetailsPanelProps {
  entry: EntryData;
  /** Whether the browser may show `folder`; usages elsewhere are listed without a link. */
  canOpen: (folder: string) => boolean;
  onOpenFolder: (folder: string) => void;
}

export function DetailsPanel({ entry, canOpen, onOpenFolder }: DetailsPanelProps) {
  const usages = useUsages(entry.id);
  return (
    <aside className="cab-details" aria-label="Details">
      <FilePreview entry={entry} />
      <h3 className="cab-details-name">{entry.name}</h3>
      <dl className="cab-details-list">
        <Row term="Kind" value={entry.kind} />
        {entry.size !== null && <Row term="Size" value={humanSize(entry.size)} />}
        {entry.mime && <Row term="Type" value={entry.mime} />}
        <Row term="Added" value={formatDate(entry.created_at)} />
        <Row term="Source" value={entry.source} />
      </dl>
      {usages && usages.length > 0 && (
        <section className="cab-usages">
          <h4>Used in</h4>
          <ul>
            {usages.map((usage) => (
              <li key={usage.id}>
                {canOpen(usage.folder) ? (
                  <button type="button" className="cab-link-button" onClick={() => onOpenFolder(usage.folder)}>
                    {usage.folder || 'Files'}
                  </button>
                ) : (
                  <span>{usage.folder || 'Files'}</span>
                )}
              </li>
            ))}
          </ul>
        </section>
      )}
    </aside>
  );
}

function Row({ term, value }: { term: string; value: string }) {
  return (
    <>
      <dt>{term}</dt>
      <dd>{value}</dd>
    </>
  );
}

function useUsages(id: string): EntryData[] | null {
  const { client } = useCabinet();
  const [usages, setUsages] = useState<{ id: string; list: EntryData[] } | null>(null);
  useEffect(() => {
    let current = true;
    client.entry(id).then(
      (details) => current && setUsages({ id, list: details.usages }),
      () => current && setUsages({ id, list: [] }),
    );
    return () => {
      current = false;
    };
  }, [client, id]);
  return usages?.id === id ? usages.list : null;
}
