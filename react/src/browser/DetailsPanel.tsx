import { useEffect, useState } from 'react';
import { useCabinet } from '../context';
import { useCustomization, useLabels } from '../customize';
import { FilePreview } from '../FilePreview';
import { formatDate, humanSize, safeHref } from '../format';
import type { EntryData, EntryDetails, ReferenceData } from '../types';

export interface DetailsPanelProps {
  entry: EntryData;
}

export function DetailsPanel({ entry }: DetailsPanelProps) {
  const labels = useLabels();
  const { slots } = useCustomization();
  const details = useDetails(entry.id);
  const Top = slots.detailsTop;
  const Bottom = slots.detailsBottom;
  const original = entry.info.url;
  return (
    <aside className="cab-details" aria-label={labels.details}>
      {Top && <Top entry={entry} details={details} />}
      <FilePreview entry={entry} />
      <h3 className="cab-details-name">{entry.name}</h3>
      <dl className="cab-details-list">
        <Row term={labels.kind} value={labels.kindName(entry.kind)} />
        {entry.size !== null && <Row term={labels.size} value={humanSize(entry.size)} />}
        {entry.mime && <Row term={labels.type} value={entry.mime} />}
        <Row term={labels.added} value={formatDate(entry.created_at)} />
        <Row term={labels.source} value={entry.source} />
        {entry.sync && <Row term={labels.sync} value={labels.syncState(entry.sync.state)} />}
        {entry.sync?.synced_at && <Row term={labels.synced} value={formatDate(entry.sync.synced_at)} />}
        {entry.sync && original && (
          <>
            <dt>{labels.original}</dt>
            <dd>
              <a href={safeHref(original)} target="_blank" rel="noopener noreferrer">
                {labels.openOnline}
              </a>
            </dd>
          </>
        )}
      </dl>
      {details && details.references.length > 0 && <References references={details.references} />}
      {Bottom && <Bottom entry={entry} details={details} />}
    </aside>
  );
}

function References({ references }: { references: ReferenceData[] }) {
  const labels = useLabels();
  return (
    <section className="cab-references">
      <h4>{labels.usedIn}</h4>
      <ul>
        {references.map((reference) => {
          const title = reference.title ?? labels.referenceTitle(reference.model_type, reference.model_key);
          const href = reference.url ? safeHref(reference.url) : undefined;
          return (
            <li key={`${reference.model_type}:${reference.model_key}:${reference.role}`}>
              {href ? <a href={href}>{title}</a> : <span>{title}</span>}
              <span className="cab-role">{labels.role(reference.role)}</span>
            </li>
          );
        })}
      </ul>
    </section>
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

function useDetails(id: string): EntryDetails | null {
  const { client } = useCabinet();
  const [details, setDetails] = useState<{ id: string; value: EntryDetails | null } | null>(null);
  useEffect(() => {
    let current = true;
    client.entry(id).then(
      (value) => current && setDetails({ id, value: { ...value, references: value.references ?? [] } }),
      () => current && setDetails({ id, value: null }),
    );
    return () => {
      current = false;
    };
  }, [client, id]);
  return details?.id === id ? details.value : null;
}
