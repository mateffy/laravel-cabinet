import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CabinetError } from '../src/client';
import { ConnectionsPanel, type ConnectionsPanelProps } from '../src/ConnectionsPanel';
import { CabinetProvider } from '../src/context';
import type { Customization } from '../src/customize';
import { connection, fakeClient, listing } from './fixtures';

afterEach(cleanup);

function setup(options: { client?: ReturnType<typeof fakeClient>; props?: Partial<ConnectionsPanelProps>; customization?: Customization } = {}) {
  const client = options.client ?? fakeClient(() => listing());
  render(
    <CabinetProvider client={client} {...(options.customization ?? {})}>
      <ConnectionsPanel {...(options.props ?? {})} />
    </CabinetProvider>,
  );
  return client;
}

async function openConnect() {
  fireEvent.click(await screen.findByRole('button', { name: /Connect/ }));
  return screen.getByRole('dialog', { name: 'Connect an account' });
}

describe('ConnectionsPanel', () => {
  it('shows a failure of the list and tries again', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.connections).mockRejectedValueOnce(new CabinetError(500, 'The connections failed.')).mockResolvedValue([]);
    setup({ client });

    expect(await screen.findByText('The connections failed.')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByText('There are no connections.')).toBeTruthy();
  });

  it('reports a failed sync and a failed remove', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.connections).mockResolvedValue([connection()]);
    vi.mocked(client.syncConnection).mockRejectedValue(new CabinetError(500, 'The sync failed.'));
    vi.mocked(client.deleteConnection).mockRejectedValue(new CabinetError(500, 'The connection is busy.'));
    const failed = vi.fn();
    setup({ client, customization: { on: { error: failed } } });

    fireEvent.click(await screen.findByRole('button', { name: 'Sync now: Marketing' }));
    expect(await screen.findByText('The sync failed.')).toBeTruthy();
    expect(failed).toHaveBeenCalledWith(expect.objectContaining({ message: 'The sync failed.' }));

    fireEvent.click(screen.getByRole('button', { name: 'Remove: Marketing' }));
    const dialog = screen.getByRole('dialog', { name: 'Remove “Marketing”?' });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Remove' }));
    expect(await screen.findByText('The connection is busy.')).toBeTruthy();
    expect(failed).toHaveBeenCalledWith(expect.objectContaining({ message: 'The connection is busy.' }));
  });

  it('shows a connection whose connector the app does not know, and its missing sync date', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.connections).mockResolvedValue([connection({ connector: 'other', synced_at: null })]);
    setup({ client });

    expect(await screen.findByText(/other · connections\/marketing/)).toBeTruthy();
    expect(screen.getByText('Not synced yet')).toBeTruthy();
  });

  it('connects with a form, sends numbers as numbers, and keeps the secrets as they are', async () => {
    const client = setup({ props: { mountParent: '' } });

    const dialog = await openConnect();
    fireEvent.change(within(dialog).getByLabelText('Service'), { target: { value: 'sftp' } });
    fireEvent.change(within(dialog).getByLabelText('Name'), { target: { value: 'Globex SFTP' } });
    expect(within(dialog).getByLabelText('Folder')).toHaveProperty('value', 'globex-sftp');

    fireEvent.change(within(dialog).getByLabelText('Host'), { target: { value: '  files.globex.example  ' } });
    fireEvent.change(within(dialog).getByLabelText('Port'), { target: { value: '2222' } });
    fireEvent.change(within(dialog).getByLabelText('User name'), { target: { value: 'acme' } });
    fireEvent.change(within(dialog).getByLabelText('Private key'), { target: { value: '-----BEGIN KEY-----' } });
    await act(async () => fireEvent.submit(within(dialog).getByRole('button', { name: 'Connect' })));

    expect(client.createConnection).toHaveBeenCalledWith({
      connector: 'sftp',
      name: 'Globex SFTP',
      mount: 'globex-sftp',
      config: { host: 'files.globex.example', port: 2222, username: 'acme' },
      credentials: { private_key: '-----BEGIN KEY-----' },
    });
  });

  it('takes a typed folder and does nothing when the connector is gone', async () => {
    const client = fakeClient(() => listing());
    const { rerender } = render(
      <CabinetProvider client={client}>
        <ConnectionsPanel />
      </CabinetProvider>,
    );

    const dialog = await openConnect();
    fireEvent.change(within(dialog).getByLabelText('Service'), { target: { value: 'webdav' } });
    fireEvent.change(within(dialog).getByLabelText('Name'), { target: { value: 'Acme' } });
    fireEvent.change(within(dialog).getByLabelText('Folder'), { target: { value: 'brand/acme' } });
    expect(within(dialog).getByLabelText('Folder')).toHaveProperty('value', 'brand/acme');

    rerender(
      <CabinetProvider client={client}>
        <ConnectionsPanel connectors={[]} />
      </CabinetProvider>,
    );
    await act(async () => fireEvent.submit(within(dialog).getByRole('button', { name: 'Connect' })));
    expect(client.createConnection).not.toHaveBeenCalled();
  });

  it('leaves no state behind when the panel is gone before the answer', async () => {
    const client = fakeClient(() => listing());
    let resolve: ((value: ReturnType<typeof connection>[]) => void) | undefined;
    vi.mocked(client.connections).mockImplementation(() => new Promise((done) => (resolve = done)));
    const { unmount } = render(
      <CabinetProvider client={client}>
        <ConnectionsPanel />
      </CabinetProvider>,
    );
    unmount();
    await act(async () => resolve?.([connection()]));
    expect(client.connections).toHaveBeenCalledOnce();
  });

  it('shows the field errors and the plain message of a refused connection', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.createConnection).mockRejectedValueOnce(
      new CabinetError(422, 'The form is not valid.', { name: ['Pick another name.'], 'config.url': ['The URL is wrong.'] }),
    );
    setup({ client });

    const dialog = await openConnect();
    fireEvent.change(within(dialog).getByLabelText('Service'), { target: { value: 'webdav' } });
    fireEvent.change(within(dialog).getByLabelText('Name'), { target: { value: 'Acme' } });
    fireEvent.change(within(dialog).getByLabelText('URL'), { target: { value: 'https://dav.acme.example' } });
    await act(async () => fireEvent.submit(within(dialog).getByRole('button', { name: 'Connect' })));

    expect(within(dialog).getByText('Pick another name.')).toBeTruthy();
    expect(within(dialog).getByText('The URL is wrong.')).toBeTruthy();
    expect(within(dialog).getByLabelText('URL').getAttribute('aria-invalid')).toBe('true');

    vi.mocked(client.createConnection).mockRejectedValueOnce(new CabinetError(500, 'The server is down.'));
    await act(async () => fireEvent.submit(within(dialog).getByRole('button', { name: 'Connect' })));
    expect(within(dialog).getByRole('alert')).toHaveProperty('textContent', 'The server is down.');
  });

  it('closes the connect dialog and the remove dialog without changing anything', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.connections).mockResolvedValue([connection()]);
    setup({ client });

    const dialog = await openConnect();
    fireEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    expect(screen.queryByRole('dialog')).toBeNull();

    const connect = await openConnect();
    fireEvent.keyDown(connect, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Remove: Marketing' }));
    const remove = screen.getByRole('dialog', { name: 'Remove “Marketing”?' });
    fireEvent.click(within(remove).getByRole('button', { name: 'Cancel' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(client.deleteConnection).not.toHaveBeenCalled();
  });

  it('offers no connect button without connectors, and keeps an oauth link disabled without a name', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.connections).mockResolvedValue([]);
    setup({ client, props: { connectors: [] } });
    expect(await screen.findByText('There are no connections.')).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Connect/ })).toBeNull();
    expect(client.connections).toHaveBeenCalled();

    cleanup();
    setup({ client: fakeClient(() => listing()) });
    const dialog = await openConnect();
    const oauth = within(dialog).getByText('Continue to Microsoft 365').closest('a');
    expect(oauth?.hasAttribute('href')).toBe(false);
    expect(oauth?.getAttribute('aria-disabled')).toBe('true');
  });
});
