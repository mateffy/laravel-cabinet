import { type FormEvent, useCallback, useEffect, useId, useState } from 'react';
import { Toasts, useToasts } from './browser/Toasts';
import type { CabinetError } from './client';
import { builtinConnectors, type ConnectorField, type ConnectorInfo, mountFor } from './connectors';
import { useCabinet } from './context';
import { type Customization, CustomizationScope, useCustomization, useLabels } from './customize';
import { formatDate } from './format';
import { asCabinetError } from './hooks';
import { Icon } from './icons';
import { Modal } from './Modal';
import type { ConnectionData } from './types';

export interface ConnectionsPanelProps extends Customization {
  /** The connectors that the user can connect. Default: the built-in connectors. */
  connectors?: ConnectorInfo[];
  /** The folder for new mounts. A connection named "Marketing" gets `connections/marketing`. */
  mountParent?: string;
  className?: string;
}

export interface ConnectionsState {
  connections: ConnectionData[] | null;
  error: CabinetError | null;
  refresh: () => void;
}

/** The connections of the app: `GET /connections`. */
export function useConnections(): ConnectionsState {
  const { client } = useCabinet();
  const [connections, setConnections] = useState<ConnectionData[] | null>(null);
  const [error, setError] = useState<CabinetError | null>(null);
  const [version, setVersion] = useState(0);
  useEffect(() => {
    let current = true;
    client.connections().then(
      (list) => {
        if (!current) return;
        setConnections(list);
        setError(null);
      },
      (failure: unknown) => current && setError(asCabinetError(failure)),
    );
    return () => {
      current = false;
    };
  }, [client, version]);
  const refresh = useCallback(() => setVersion((version) => version + 1), []);
  return { connections, error, refresh };
}

/** Lists the connections, and connects, syncs, and removes them. */
export function ConnectionsPanel({ connectors = builtinConnectors, mountParent = 'connections', className, ...customization }: ConnectionsPanelProps) {
  const custom = useCustomization(customization);
  const { labels } = custom;
  const { client, theme } = useCabinet();
  const { connections, error, refresh } = useConnections();
  const toasts = useToasts();
  const headingId = useId();
  const [connecting, setConnecting] = useState(false);
  const [removing, setRemoving] = useState<ConnectionData | null>(null);

  function report(failure: unknown) {
    const cabinetError = asCabinetError(failure);
    toasts.push(cabinetError.message);
    custom.on.error?.(cabinetError);
  }

  async function sync(connection: ConnectionData) {
    try {
      await client.syncConnection(connection.id);
      toasts.push(labels.syncStarted, 'info');
    } catch (failure) {
      report(failure);
    }
  }

  async function remove(connection: ConnectionData, deleteEntries: boolean) {
    setRemoving(null);
    try {
      await client.deleteConnection(connection.id, { deleteEntries });
    } catch (failure) {
      report(failure);
    }
    refresh();
  }

  const label = (name: string) => connectors.find((connector) => connector.name === name)?.label ?? name;

  return (
    <CustomizationScope value={custom}>
      <section className={['cab-root cab-connections', className].filter(Boolean).join(' ')} data-theme={theme} aria-labelledby={headingId}>
        <header className="cab-connections-header">
          <h2 id={headingId}>{labels.connections}</h2>
          {connectors.length > 0 && (
            <button type="button" className="cab-button cab-button-primary" onClick={() => setConnecting(true)}>
              <Icon name="plug" /> {labels.connect}
            </button>
          )}
        </header>
        {error && !connections && (
          <div className="cab-state">
            <p>{error.message}</p>
            <button type="button" className="cab-button" onClick={refresh}>
              {labels.tryAgain}
            </button>
          </div>
        )}
        {connections?.length === 0 && <p className="cab-state cab-muted">{labels.noConnections}</p>}
        {connections && connections.length > 0 && (
          <ul className="cab-connection-list">
            {connections.map((connection) => (
              <li key={connection.id} className="cab-connection" data-state={connection.state}>
                <span className="cab-connection-icon">
                  <Icon name="mount" />
                </span>
                <div className="cab-connection-text">
                  <strong>{connection.name}</strong>
                  <span className="cab-muted">
                    {label(connection.connector)} · {connection.mount}
                  </span>
                  <span className="cab-muted">{connection.synced_at ? labels.lastSynced(formatDate(connection.synced_at)) : labels.neverSynced}</span>
                  {connection.error && <span className="cab-field-error">{connection.error}</span>}
                </div>
                <span className="cab-state-badge" data-state={connection.state}>
                  {labels.connectionState(connection.state)}
                </span>
                <div className="cab-connection-actions">
                  <button type="button" className="cab-button" onClick={() => void sync(connection)} aria-label={`${labels.syncNow}: ${connection.name}`}>
                    <Icon name="refresh" /> {labels.syncNow}
                  </button>
                  <button type="button" className="cab-button" onClick={() => setRemoving(connection)} aria-label={`${labels.removeConnection}: ${connection.name}`}>
                    {labels.removeConnection}
                  </button>
                </div>
              </li>
            ))}
          </ul>
        )}
        <Toasts toasts={toasts.toasts} onDismiss={toasts.dismiss} />
      </section>
      <Modal open={connecting} onClose={() => setConnecting(false)} title={labels.connectTitle} className="cab-connect-dialog">
        {connecting && (
          <ConnectForm
            connectors={connectors}
            mountParent={mountParent}
            onClose={() => setConnecting(false)}
            onConnected={() => {
              setConnecting(false);
              refresh();
            }}
          />
        )}
      </Modal>
      <RemoveDialog connection={removing} onClose={() => setRemoving(null)} onRemove={remove} />
    </CustomizationScope>
  );
}

function ConnectForm({
  connectors,
  mountParent,
  onClose,
  onConnected,
}: {
  connectors: ConnectorInfo[];
  mountParent: string;
  onClose: () => void;
  onConnected: () => void;
}) {
  const labels = useLabels();
  const { client } = useCabinet();
  const id = useId();
  const [connectorName, setConnectorName] = useState(connectors[0]?.name ?? '');
  const [name, setName] = useState('');
  const [mount, setMount] = useState<string | null>(null);
  const [config, setConfig] = useState<Record<string, string>>({});
  const [credentials, setCredentials] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<CabinetError | null>(null);
  const connector = connectors.find((item) => item.name === connectorName);
  const mountPath = mount ?? mountFor(mountParent, name);
  const errors = failure?.errors ?? {};

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!connector || connector.oauth) return;
    setBusy(true);
    try {
      await client.createConnection({
        connector: connector.name,
        name: name.trim(),
        mount: mountPath,
        config: values(connector.config, config),
        credentials: values(connector.credentials, credentials),
      });
      onConnected();
    } catch (error) {
      setFailure(asCabinetError(error));
    } finally {
      setBusy(false);
    }
  }

  function field(group: 'config' | 'credentials', item: ConnectorField) {
    const state = group === 'config' ? config : credentials;
    const set = group === 'config' ? setConfig : setCredentials;
    const fieldId = `${id}-${group}-${item.name}`;
    const messages = errors[`${group}.${item.name}`] ?? [];
    const change = (value: string) => set((values) => ({ ...values, [item.name]: value }));
    const common = {
      id: fieldId,
      className: 'cab-input-control',
      value: state[item.name] ?? '',
      required: item.required,
      placeholder: item.placeholder,
      'aria-invalid': messages.length > 0 || undefined,
    };
    return (
      <div key={fieldId} className="cab-field">
        <label htmlFor={fieldId} className="cab-field-label">
          {item.label}
        </label>
        {item.type === 'textarea' ? (
          <textarea {...common} rows={4} onChange={(event) => change(event.currentTarget.value)} />
        ) : (
          <input
            {...common}
            type={item.type ?? 'text'}
            autoComplete={item.type === 'password' ? 'new-password' : 'off'}
            onChange={(event) => change(event.currentTarget.value)}
          />
        )}
        <FieldErrors messages={messages} />
      </div>
    );
  }

  const ready = name.trim() !== '' && mountPath !== '';

  return (
    <form className="cab-action-form" onSubmit={submit}>
      <div className="cab-field">
        <label htmlFor={`${id}-connector`} className="cab-field-label">
          {labels.connector}
        </label>
        <select id={`${id}-connector`} className="cab-input-control" value={connectorName} data-autofocus onChange={(event) => setConnectorName(event.currentTarget.value)}>
          {connectors.map((item) => (
            <option key={item.name} value={item.name}>
              {item.label}
            </option>
          ))}
        </select>
      </div>
      <div className="cab-field">
        <label htmlFor={`${id}-name`} className="cab-field-label">
          {labels.connectionName}
        </label>
        <input id={`${id}-name`} className="cab-input-control" value={name} required onChange={(event) => setName(event.currentTarget.value)} />
        <FieldErrors messages={errors.name ?? []} />
      </div>
      <div className="cab-field">
        <label htmlFor={`${id}-mount`} className="cab-field-label">
          {labels.mount}
        </label>
        <input id={`${id}-mount`} className="cab-input-control" value={mountPath} required onChange={(event) => setMount(event.currentTarget.value)} />
        <FieldErrors messages={errors.mount ?? []} />
      </div>
      {connector && !connector.oauth && (
        <>
          {connector.config.map((item) => field('config', item))}
          {connector.credentials.map((item) => field('credentials', item))}
        </>
      )}
      {failure && Object.keys(errors).length === 0 && (
        <p className="cab-field-error" role="alert">
          {failure.message}
        </p>
      )}
      <footer className="cab-modal-footer cab-action-footer">
        <button type="button" className="cab-button" onClick={onClose}>
          {labels.cancel}
        </button>
        {connector?.oauth ? (
          <a
            className="cab-button cab-button-primary"
            href={ready ? client.connectUrl(connector.name, name.trim(), mountPath) : undefined}
            aria-disabled={!ready || undefined}
          >
            {labels.continueTo(connector.label)}
          </a>
        ) : (
          <button type="submit" className="cab-button cab-button-primary" disabled={busy || !ready}>
            {labels.connect}
          </button>
        )}
      </footer>
    </form>
  );
}

function RemoveDialog({
  connection,
  onClose,
  onRemove,
}: {
  connection: ConnectionData | null;
  onClose: () => void;
  onRemove: (connection: ConnectionData, deleteEntries: boolean) => void;
}) {
  const labels = useLabels();
  const [deleteEntries, setDeleteEntries] = useState(false);
  useEffect(() => setDeleteEntries(false), [connection]);
  return (
    <Modal
      open={connection !== null}
      onClose={onClose}
      title={connection ? labels.removeConnectionTitle(connection.name) : ''}
      footer={
        <>
          <button type="button" className="cab-button" data-autofocus onClick={onClose}>
            {labels.cancel}
          </button>
          <button type="button" className="cab-button cab-button-danger" onClick={() => connection && onRemove(connection, deleteEntries)}>
            {labels.removeConnection}
          </button>
        </>
      }
    >
      <p>{labels.removeConnectionText}</p>
      <label className="cab-check">
        <input type="checkbox" checked={deleteEntries} onChange={(event) => setDeleteEntries(event.currentTarget.checked)} />
        {labels.deleteEntries}
      </label>
    </Modal>
  );
}

function FieldErrors({ messages }: { messages: string[] }) {
  return messages.map((message) => (
    <p key={message} className="cab-field-error">
      {message}
    </p>
  ));
}

/** The filled fields, with numbers as numbers. */
function values(fields: ConnectorField[], state: Record<string, string>): Record<string, unknown> {
  const result: Record<string, unknown> = {};
  for (const field of fields) {
    const raw = state[field.name] ?? '';
    const value = field.type === 'password' ? raw : raw.trim();
    if (value) result[field.name] = field.type === 'number' ? Number(value) : value;
  }
  return result;
}
