import { useLabels } from '../customize';
import { Icon } from '../icons';
import type { SyncState } from '../types';

const icons: Partial<Record<SyncState, string>> = { pending: 'pending', missing: 'warning', failed: 'warning' };

/** Shows the states that need attention: pending, missing, and failed. */
export function SyncBadge({ state }: { state: SyncState }) {
  const labels = useLabels();
  const icon = icons[state];
  if (!icon) return null;
  const text = labels.syncState(state);
  return (
    <span className="cab-sync-badge" data-state={state} role="img" aria-label={text} title={text}>
      <Icon name={icon} />
    </span>
  );
}
