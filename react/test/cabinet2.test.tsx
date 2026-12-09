import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CabinetError } from '../src/client';
import { ConnectionsPanel } from '../src/ConnectionsPanel';
import { CabinetProvider } from '../src/context';
import type { ClientAction } from '../src/customize';
import { FileBrowser } from '../src/FileBrowser';
import { FileInput } from '../src/FileInput';
import { FilePicker } from '../src/FilePicker';
import type { ActionInfo, EntryData } from '../src/types';
import { connection, entry, fakeClient, listing, mountListing } from './fixtures';

afterEach(cleanup);

const sendToClient: ActionInfo = {
  name: 'send-to-client',
  label: 'Send to client',
  icon: 'external',
  kinds: [],
  sources: [],
  many: true,
  confirm: 'Send the file to the client?',
  danger: false,
  input: [
    {
      name: 'channel',
      label: 'Channel',
      type: 'select',
      options: [
        { value: 'mail', label: 'Mail' },
        { value: 'portal', label: 'Portal' },
      ],
    },
  ],
};

async function openMenu(name: RegExp) {
  fireEvent.contextMenu(await screen.findByRole('option', { name }));
  return screen.getByRole('menu');
}

describe('mounts', () => {
  it('shows remote files and sync states, and hides the upload tools', async () => {
    render(
      <CabinetProvider client={fakeClient(() => mountListing())}>
        <FileBrowser root="connections" path="connections/marketing" />
      </CabinetProvider>,
    );

    expect(await screen.findByRole('option', { name: /front\.jpg/ })).toBeTruthy();
    expect(screen.getAllByRole('option', { name: /banner\.png/ })).toHaveLength(1);
    expect(screen.getByRole('img', { name: 'Copying' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Upload/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /New folder/ })).toBeNull();
  });

  it('offers the sync actions for remote entries and runs them on the server', async () => {
    const client = fakeClient(() => mountListing());
    render(
      <CabinetProvider client={client}>
        <FileBrowser root="connections" path="connections/marketing" />
      </CabinetProvider>,
    );

    const menu = await openMenu(/banner\.png/);
    expect(within(menu).getByRole('menuitem', { name: 'Copy to cabinet…' })).toBeTruthy();
    expect(within(menu).getByRole('menuitem', { name: 'Detach' })).toBeTruthy();
    fireEvent.click(within(menu).getByRole('menuitem', { name: 'Refresh' }));

    await waitFor(() => expect(client.runAction).toHaveBeenCalledWith('refresh', ['USED1'], undefined));
  });

  it('adds a remote file to a folder from the menu', async () => {
    const added: EntryData[][] = [];
    const root = listing({
      folder: { path: '', name: '', label: 'Files', kind: 'structure', editable: false },
      breadcrumbs: [{ path: '', label: 'Files' }],
      folders: [{ path: 'logos', name: 'logos', label: 'Logos', kind: 'fixed', editable: false }],
    });
    const client = fakeClient((path) => (path === 'connections/marketing' ? mountListing() : root));
    render(
      <CabinetProvider client={client} on={{ added: (entries) => added.push(entries) }}>
        <FileBrowser root="" path="connections/marketing" />
      </CabinetProvider>,
    );

    const menu = await openMenu(/front\.jpg/);
    expect(within(menu).getByRole('menuitem', { name: 'Open original' }).getAttribute('href')).toBe('https://acme.sharepoint.example/front.jpg');
    fireEvent.click(within(menu).getByRole('menuitem', { name: 'Add to folder…' }));
    const dialog = await screen.findByRole('dialog', { name: 'Add 1 file to a folder' });
    fireEvent.click(await within(dialog).findByRole('button', { name: 'Logos' }));
    await act(async () => fireEvent.click(within(dialog).getByRole('button', { name: 'Add here' })));

    expect(client.addRemote).toHaveBeenCalledWith('01JCONN0000000000000000001', 'DRIVEITEM1', 'logos');
    expect(added.at(-1)?.map((item) => item.id)).toEqual(['entry-DRIVEITEM1']);
  });

  it('loads the next page with the cursor', async () => {
    const client = fakeClient(() => listing({ cursor: 'page-2' }));
    vi.mocked(client.list).mockImplementation(async (_path, options) =>
      options?.cursor === 'page-2' ? listing({ entries: [entry({ id: 'second', name: 'second.png' })], cursor: null }) : listing({ cursor: 'page-2' }),
    );
    render(
      <CabinetProvider client={client}>
        <FileBrowser root="crm/contacts/42" />
      </CabinetProvider>,
    );

    fireEvent.click(await screen.findByRole('button', { name: 'Load more' }));

    expect(await screen.findByRole('option', { name: /second\.png/ })).toBeTruthy();
    expect(screen.getByRole('option', { name: /logo\.png/ })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Load more' })).toBeNull();
  });
});

describe('FilePicker and FileInput with remote files', () => {
  it('turns a picked remote file into an entry', async () => {
    const client = fakeClient(() => mountListing());
    const onPick = vi.fn();
    render(
      <CabinetProvider client={client}>
        <FilePicker open onClose={() => {}} onPick={onPick} root="connections/marketing" />
      </CabinetProvider>,
    );

    fireEvent.click(await screen.findByRole('option', { name: /front\.jpg/ }));
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Pick' })));

    expect(client.addRemote).toHaveBeenCalledWith('01JCONN0000000000000000001', 'DRIVEITEM1', 'connections/marketing');
    expect(onPick.mock.calls[0]?.[0].map((picked: EntryData) => picked.id)).toEqual(['entry-DRIVEITEM1']);
  });

  it('keeps the dialog open and shows the rule message when the server refuses', async () => {
    const client = fakeClient(() => mountListing());
    vi.mocked(client.addRemote).mockRejectedValue(new CabinetError(422, 'this folder accepts image, not pdf'));
    const onPick = vi.fn();
    render(
      <CabinetProvider client={client}>
        <FilePicker open onClose={() => {}} onPick={onPick} root="connections/marketing" />
      </CabinetProvider>,
    );

    fireEvent.doubleClick(await screen.findByRole('option', { name: /front\.jpg/ }));

    expect(await screen.findByText('this folder accepts image, not pdf')).toBeTruthy();
    expect(onPick).not.toHaveBeenCalled();
  });

  it('posts the entry IDs of picked remote files', async () => {
    function Field() {
      const [value, setValue] = useState<EntryData[]>([]);
      return <FileInput name="gallery" label="Gallery" value={value} onChange={setValue} root="connections/marketing" />;
    }
    const { container } = render(
      <CabinetProvider client={fakeClient(() => mountListing())}>
        <Field />
      </CabinetProvider>,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Choose files' }));
    fireEvent.click(await screen.findByRole('option', { name: /front\.jpg/ }));
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Pick' })));

    const values = Array.from(container.querySelectorAll<HTMLInputElement>('input[name="gallery[]"]'), (input) => input.value);
    expect(values).toEqual(['entry-DRIVEITEM1']);
  });
});

describe('server actions', () => {
  it('asks the question and the input, runs the action, and applies the result', async () => {
    const client = fakeClient(() => listing({ actions: [sendToClient] }));
    vi.mocked(client.runAction).mockResolvedValue({ message: 'Sent to Acme Corp.', refresh: true, download_url: null, redirect_url: null, entries: [] });
    const actionDone = vi.fn();
    render(
      <CabinetProvider client={client} on={{ actionDone }}>
        <FileBrowser root="crm/contacts/42" />
      </CabinetProvider>,
    );

    fireEvent.click(within(await openMenu(/logo\.png/)).getByRole('menuitem', { name: 'Send to client' }));
    const dialog = await screen.findByRole('dialog', { name: 'Send to client' });
    expect(within(dialog).getByText('Send the file to the client?')).toBeTruthy();
    fireEvent.change(within(dialog).getByLabelText('Channel'), { target: { value: 'portal' } });
    await act(async () => fireEvent.click(within(dialog).getByRole('button', { name: 'Send to client' })));

    expect(client.runAction).toHaveBeenCalledWith('send-to-client', ['01JACME0000000000000000001'], { channel: 'portal' });
    expect(await screen.findByText('Sent to Acme Corp.')).toBeTruthy();
    expect(actionDone).toHaveBeenCalledWith('send-to-client', expect.objectContaining({ refresh: true }), [expect.objectContaining({ name: 'logo.png' })]);
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('shows validation errors next to the field', async () => {
    const client = fakeClient(() => listing({ actions: [sendToClient] }));
    vi.mocked(client.runAction).mockRejectedValue(new CabinetError(422, 'The input is not valid.', { 'input.channel': ['Choose a channel.'] }));
    render(
      <CabinetProvider client={client}>
        <FileBrowser root="crm/contacts/42" />
      </CabinetProvider>,
    );

    fireEvent.click(within(await openMenu(/logo\.png/)).getByRole('menuitem', { name: 'Send to client' }));
    const dialog = await screen.findByRole('dialog', { name: 'Send to client' });
    await act(async () => fireEvent.click(within(dialog).getByRole('button', { name: 'Send to client' })));

    expect(within(dialog).getByText('Choose a channel.')).toBeTruthy();
  });

  it('shows each built-in action once, and only the built-ins that the server lists', async () => {
    const builtin = (name: string, label: string): ActionInfo => ({ ...sendToClient, name, label, confirm: null, input: [] });
    render(
      <CabinetProvider client={fakeClient(() => listing({ actions: [builtin('rename', 'Rename'), builtin('delete', 'Delete'), sendToClient] }))}>
        <FileBrowser root="crm/contacts/42" />
      </CabinetProvider>,
    );

    const menu = await openMenu(/logo\.png/);
    const names = within(menu).getAllByRole('menuitem').map((item) => item.textContent);
    expect(names).toEqual(['Open', 'Rename', 'Send to client', 'Delete']);
  });

  it('shows server actions only for the kinds and sources they accept', async () => {
    render(
      <CabinetProvider client={fakeClient(() => listing({ actions: [{ ...sendToClient, kinds: ['pdf'] }] }))}>
        <FileBrowser root="crm/contacts/42" />
      </CabinetProvider>,
    );

    const menu = await openMenu(/logo\.png/);
    expect(within(menu).queryByRole('menuitem', { name: 'Send to client' })).toBeNull();
  });
});

describe('customization', () => {
  it('runs client actions and hides actions by name; component values win', async () => {
    const run = vi.fn();
    const tag: ClientAction = { name: 'tag', label: 'Tag', run };
    render(
      <CabinetProvider client={fakeClient(() => listing({ actions: [sendToClient] }))} actions={[tag]} hideActions={['send-to-client']} labels={{ upload: 'Hochladen' }}>
        <FileBrowser root="crm/contacts/42" hideActions={['delete']} labels={{ upload: 'Datei hochladen' }} />
      </CabinetProvider>,
    );

    expect(await screen.findByRole('button', { name: /Datei hochladen/ })).toBeTruthy();
    const menu = await openMenu(/logo\.png/);
    expect(within(menu).queryByRole('menuitem', { name: 'Delete' })).toBeNull();
    expect(within(menu).queryByRole('menuitem', { name: 'Send to client' })).toBeNull();
    fireEvent.click(within(menu).getByRole('menuitem', { name: 'Tag' }));

    await waitFor(() => expect(run).toHaveBeenCalledOnce());
    expect(run.mock.calls[0]?.[0].entries.map((item: EntryData) => item.name)).toEqual(['logo.png']);
    expect(run.mock.calls[0]?.[0].folder.path).toBe('crm/contacts/42');
  });

  it('renders slots and replaces the icons', async () => {
    render(
      <CabinetProvider
        client={fakeClient(() => listing())}
        components={{ Icon: ({ name }) => <i data-icon={name} /> }}
        slots={{
          toolbarEnd: ({ folder }) => <span>Folder {folder?.label}</span>,
          tileBadge: ({ item }) => (item.type === 'entry' ? <span>New</span> : null),
          detailsBottom: ({ entry }) => <p>Notes for {entry.name}</p>,
        }}
      >
        <FileBrowser root="crm/contacts/42" />
      </CabinetProvider>,
    );

    expect(await screen.findByText('Folder Acme Corp')).toBeTruthy();
    expect(screen.getAllByText('New')).toHaveLength(1);
    expect(document.querySelector('[data-icon="upload"]')).toBeTruthy();
    fireEvent.click(screen.getByRole('option', { name: /logo\.png/ }));
    expect(await screen.findByText('Notes for logo.png')).toBeTruthy();
  });

  it('lists the references of an entry in the details', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.entry).mockResolvedValue({
      entry: entry(),
      references: [{ model_type: 'listing', model_key: '7', role: 'cover', position: 0, title: 'Acme loft', url: '/listings/7' }],
    });
    render(
      <CabinetProvider client={client}>
        <FileBrowser root="crm/contacts/42" />
      </CabinetProvider>,
    );

    fireEvent.click(await screen.findByRole('option', { name: /logo\.png/ }));

    const link = await screen.findByRole('link', { name: 'Acme loft' });
    expect(link.getAttribute('href')).toBe('/listings/7');
    expect(screen.getByText('Used in')).toBeTruthy();
    expect(screen.getByText('cover')).toBeTruthy();
  });
});

describe('ConnectionsPanel', () => {
  it('lists connections, syncs them, and removes them with their entries', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.connections).mockResolvedValue([connection(), connection({ id: 'c2', name: 'Globex share', connector: 'webdav', state: 'failed', error: 'The password is wrong.' })]);
    render(
      <CabinetProvider client={client}>
        <ConnectionsPanel />
      </CabinetProvider>,
    );

    expect(await screen.findByText('Marketing')).toBeTruthy();
    expect(screen.getByText('The password is wrong.')).toBeTruthy();
    expect(screen.getByText('Failed')).toBeTruthy();

    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Sync now: Marketing' })));
    expect(client.syncConnection).toHaveBeenCalledWith('01JCONN0000000000000000001');
    expect(screen.getByText('The sync started.')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Remove: Globex share' }));
    const dialog = screen.getByRole('dialog', { name: 'Remove “Globex share”?' });
    fireEvent.click(within(dialog).getByRole('checkbox'));
    await act(async () => fireEvent.click(within(dialog).getByRole('button', { name: 'Remove' })));
    expect(client.deleteConnection).toHaveBeenCalledWith('c2', { deleteEntries: true });
  });

  it('connects OAuth connectors with a link and others with a form', async () => {
    const client = fakeClient(() => listing());
    render(
      <CabinetProvider client={client}>
        <ConnectionsPanel />
      </CabinetProvider>,
    );

    fireEvent.click(await screen.findByRole('button', { name: /Connect/ }));
    const dialog = screen.getByRole('dialog', { name: 'Connect an account' });
    fireEvent.change(within(dialog).getByLabelText('Service'), { target: { value: 'dropbox' } });
    fireEvent.change(within(dialog).getByLabelText('Name'), { target: { value: 'Acme Dropbox' } });
    expect(within(dialog).getByRole('link', { name: 'Continue to Dropbox' }).getAttribute('href')).toBe(
      '/cabinet/connections/connect/dropbox?name=Acme%20Dropbox&mount=connections%2Facme-dropbox',
    );

    fireEvent.change(within(dialog).getByLabelText('Service'), { target: { value: 'webdav' } });
    fireEvent.change(within(dialog).getByLabelText('URL'), { target: { value: 'https://dav.acme.example' } });
    fireEvent.change(within(dialog).getByLabelText('User name'), { target: { value: 'acme' } });
    fireEvent.change(within(dialog).getByLabelText('Password'), { target: { value: ' secret ' } });
    await act(async () => fireEvent.submit(within(dialog).getByRole('button', { name: 'Connect' })));

    expect(client.createConnection).toHaveBeenCalledWith({
      connector: 'webdav',
      name: 'Acme Dropbox',
      mount: 'connections/acme-dropbox',
      config: { url: 'https://dav.acme.example', username: 'acme' },
      credentials: { password: ' secret ' },
    });
  });
});
