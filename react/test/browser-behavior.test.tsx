import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { CabinetClient } from '../src/client';
import { CabinetError } from '../src/client';
import { CabinetProvider } from '../src/context';
import type { Customization } from '../src/customize';
import { FileBrowser, type FileBrowserProps } from '../src/FileBrowser';
import { remoteDragType } from '../src/browser/actions';
import { entry, fakeClient, listing, mountListing, remote } from './fixtures';

afterEach(cleanup);

const root = 'crm/contacts/42';
const id = '01JACME0000000000000000001';

function setup(options: { client?: CabinetClient; props?: Partial<FileBrowserProps>; customization?: Customization } = {}) {
  const client = options.client ?? fakeClient(() => listing());
  const view = render(
    <CabinetProvider client={client} {...(options.customization ?? {})}>
      <FileBrowser root={root} {...(options.props ?? {})} />
    </CabinetProvider>,
  );
  return { client, view };
}

function transfer(init: { files?: File[]; types?: string[]; data?: Record<string, string> } = {}): DataTransfer {
  const data = { ...(init.data ?? {}) };
  return {
    files: init.files ?? [],
    types: init.types ?? [],
    effectAllowed: 'none',
    dropEffect: 'none',
    setData(type: string, value: string) {
      data[type] = value;
    },
    getData(type: string) {
      return data[type] ?? '';
    },
  } as unknown as DataTransfer;
}

function clickMenu(label: string) {
  fireEvent.click(within(screen.getByRole('menu')).getByRole('menuitem', { name: label }));
}

describe('folders, renaming, and deleting', () => {
  it('makes a folder and renames it, then renames an entry', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.createFolder).mockResolvedValue({ path: 'crm/contacts/42/drafts' });
    vi.mocked(client.renameFolder).mockResolvedValue({ path: 'crm/contacts/42/labels' });
    vi.mocked(client.updateEntry).mockResolvedValue(entry({ name: 'acme.png' }));
    setup({ client });

    fireEvent.click(await screen.findByRole('button', { name: /New folder/ }));
    await waitFor(() => expect(client.createFolder).toHaveBeenCalledWith(root, 'New folder'));

    const input = await screen.findByRole<HTMLInputElement>('textbox', { name: 'New name' });
    expect(input).toHaveProperty('value', 'drafts');
    expect(input.selectionStart).toBe(0);
    expect(input.selectionEnd).toBe(6);
    fireEvent.change(input, { target: { value: 'labels' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    await waitFor(() => expect(client.renameFolder).toHaveBeenCalledWith('crm/contacts/42/drafts', 'labels'));

    fireEvent.contextMenu(screen.getByRole('option', { name: /logo\.png/ }));
    clickMenu('Rename');
    const entryInput = await screen.findByRole('textbox', { name: 'New name' });
    fireEvent.change(entryInput, { target: { value: 'acme.png' } });
    fireEvent.blur(entryInput);
    await waitFor(() => expect(client.updateEntry).toHaveBeenCalledWith(id, { name: 'acme.png' }));
  });

  it('keeps the old name when the rename field is left unchanged or canceled', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.updateEntry).mockResolvedValue(entry());
    setup({ client });

    fireEvent.keyDown(await screen.findByRole('option', { name: /logo\.png/ }), { key: 'F2' });
    const input = await screen.findByRole('textbox', { name: 'New name' });
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(client.updateEntry).not.toHaveBeenCalled();

    fireEvent.keyDown(screen.getByRole('option', { name: /logo\.png/ }), { key: 'F2' });
    const again = await screen.findByRole('textbox', { name: 'New name' });
    fireEvent.change(again, { target: { value: '   ' } });
    fireEvent.blur(again);
    expect(client.updateEntry).not.toHaveBeenCalled();
  });

  it('asks before deleting and deletes one entry, a selection, and a folder', async () => {
    const client = fakeClient(() => listing({ entries: [entry({ id: 'a', name: 'a.png' }), entry({ id: 'b', name: 'b.png' })] }));
    const deleted = vi.fn();
    const updated = vi.fn();
    setup({ client, customization: { on: { deleted, updated } } });

    const first = await screen.findByRole('option', { name: /a\.png/ });
    fireEvent.click(first);
    fireEvent.keyDown(first, { key: 'Backspace' });
    const dialog = await screen.findByRole('dialog', { name: 'Delete “a.png”?' });
    expect(within(dialog).getByText('You cannot undo this.')).toBeTruthy();
    fireEvent.click(within(dialog).getByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(client.deleteEntry).toHaveBeenCalledWith('a'));
    expect(deleted).toHaveBeenCalledWith({ entries: [expect.objectContaining({ id: 'a' })], folders: [] });

    fireEvent.click(screen.getByRole('option', { name: /b\.png/ }));
    fireEvent.keyDown(screen.getByRole('option', { name: /b\.png/ }), { key: 'Delete' });
    const many = await screen.findByRole('dialog', { name: 'Delete “b.png”?' });
    fireEvent.click(within(many).getByRole('button', { name: 'Cancel' }));
    expect(client.deleteEntry).toHaveBeenCalledTimes(1);

    fireEvent.contextMenu(screen.getByRole('option', { name: /drafts/ }));
    clickMenu('Delete');
    const folderDialog = await screen.findByRole('dialog', { name: 'Delete “drafts”?' });
    expect(within(folderDialog).getByText('Everything inside the folders is deleted too.')).toBeTruthy();
    fireEvent.click(within(folderDialog).getByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(client.deleteFolder).toHaveBeenCalledWith('crm/contacts/42/drafts'));
    expect(updated).not.toHaveBeenCalled();
  });
});

describe('moving, duplicating, and using remote files', () => {
  it('moves an entry into a folder that the dialog picks', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.updateEntry).mockResolvedValue(entry({ folder: 'crm/contacts/42/logos' }));
    setup({ client });

    fireEvent.contextMenu(await screen.findByRole('option', { name: /logo\.png/ }));
    clickMenu('Move to…');
    const dialog = await screen.findByRole('dialog', { name: 'Move 1 item' });
    fireEvent.click(await within(dialog).findByRole('button', { name: /Logos/ }));
    fireEvent.click(within(dialog).getByRole('button', { name: 'Move here' }));

    await waitFor(() => expect(client.updateEntry).toHaveBeenCalledWith(id, { folder: 'crm/contacts/42/logos' }));
  });

  it('duplicates an entry into a folder and reports it', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.duplicateEntry).mockResolvedValue(entry({ id: 'copy', name: 'logo copy.png' }));
    const added = vi.fn();
    setup({ client, customization: { on: { added } } });

    fireEvent.contextMenu(await screen.findByRole('option', { name: /logo\.png/ }));
    clickMenu('Duplicate…');
    const dialog = await screen.findByRole('dialog', { name: 'Duplicate 1 file' });
    fireEvent.click(await within(dialog).findByRole('button', { name: /Logos/ }));
    fireEvent.click(within(dialog).getByRole('button', { name: 'Duplicate here' }));

    await waitFor(() => expect(client.duplicateEntry).toHaveBeenCalledWith(id, 'crm/contacts/42/logos'));
    expect(added).toHaveBeenCalledWith([expect.objectContaining({ id: 'copy' })]);
  });

  it('adds a remote file to a folder of the cabinet', async () => {
    const client = fakeClient((path) => (path === 'connections/marketing' ? mountListing() : listing({ folders: [], entries: [] })));
    vi.mocked(client.addRemote).mockResolvedValue({ entry: entry({ id: 'used', name: 'front.jpg' }), replaced: [] });
    const added = vi.fn();
    setup({ client, props: { root: '', path: 'connections/marketing' }, customization: { on: { added } } });

    fireEvent.contextMenu(await screen.findByRole('option', { name: /front\.jpg/ }));
    clickMenu('Add to folder…');
    const dialog = await screen.findByRole('dialog', { name: 'Add 1 file to a folder' });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Add here' }));

    await waitFor(() => expect(client.addRemote).toHaveBeenCalledWith('01JCONN0000000000000000001', 'DRIVEITEM1', ''));
    expect(added).toHaveBeenCalledWith([expect.objectContaining({ id: 'used' })]);
  });
});

describe('links and uploads', () => {
  it('adds a link from the toolbar and reports the entry', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.addLink).mockResolvedValue({ entry: entry({ id: 'link1', kind: 'link', name: 'Acme' }), replaced: [] });
    const added = vi.fn();
    setup({ client, customization: { on: { added } } });

    fireEvent.click(await screen.findByRole('button', { name: /Add link/ }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Link to add' }), { target: { value: 'https://acme.example' } });
    fireEvent.submit(screen.getByRole('button', { name: 'Add' }));

    await waitFor(() => expect(client.addLink).toHaveBeenCalledWith(root, 'https://acme.example'));
    expect(added).toHaveBeenCalledWith([expect.objectContaining({ id: 'link1' })]);
  });

  it('uploads through the toolbar and shows the tray', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.upload).mockResolvedValue({ entry: entry({ id: 'new', name: 'new.png' }), replaced: [] });
    const added = vi.fn();
    const { view } = setup({ client, customization: { on: { added } } });

    const input = view.container.querySelector<HTMLInputElement>('input[type="file"]')!;
    await act(async () => fireEvent.change(input, { target: { files: [new File(['x'], 'new.png', { type: 'image/png' })] } }));

    await waitFor(() => expect(client.upload).toHaveBeenCalledWith(root, expect.any(File), expect.anything()));
    expect(added).toHaveBeenCalledWith([expect.objectContaining({ id: 'new' })]);
    expect(await screen.findByText('new.png')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Clear' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Clear' }));
    expect(screen.queryByText('new.png')).toBeNull();
  });

  it('takes pasted files and a pasted link, and ignores anything else', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.upload).mockResolvedValue({ entry: entry({ id: 'pasted', name: 'shot.png' }), replaced: [] });
    vi.mocked(client.addLink).mockResolvedValue({ entry: entry({ id: 'link', kind: 'link', name: 'Acme' }), replaced: [] });
    const added = vi.fn();
    setup({ client, customization: { on: { added } } });
    const listbox = await screen.findByRole('listbox');

    await act(async () => {
      fireEvent.paste(listbox, { clipboardData: { files: [new File(['x'], 'shot.png', { type: 'image/png' })], getData: () => '' } });
    });
    await waitFor(() => expect(client.upload).toHaveBeenCalledWith(root, expect.any(File), expect.anything()));

    fireEvent.paste(listbox, { clipboardData: { files: [], getData: () => '  https://acme.example/docs  ' } });
    await waitFor(() => expect(client.addLink).toHaveBeenCalledWith(root, 'https://acme.example/docs'));

    fireEvent.paste(listbox, { clipboardData: { files: [], getData: () => 'just some words' } });
    expect(added).toHaveBeenCalled();
    expect(client.addLink).toHaveBeenCalledTimes(1);
  });
});

describe('dragging', () => {
  it('moves a dragged entry, and takes dropped files and remote files', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.updateEntry).mockResolvedValue(entry({ folder: 'crm/contacts/42/drafts' }));
    vi.mocked(client.upload).mockResolvedValue({ entry: entry({ id: 'up', name: 'dropped.png' }), replaced: [] });
    vi.mocked(client.addRemote).mockResolvedValue({ entry: entry({ id: 'used', name: 'front.jpg' }), replaced: [] });
    const added = vi.fn();
    const updated = vi.fn();
    setup({ client, customization: { on: { added, updated } } });

    const row = await screen.findByRole('option', { name: /logo\.png/ });
    const folderRow = screen.getByRole('option', { name: /drafts/ });
    const dragged = transfer({ types: ['text/plain'] });
    fireEvent.dragStart(row, { dataTransfer: dragged });
    expect(dragged.getData('text/plain')).toBe('logo.png');
    fireEvent.dragOver(folderRow, { dataTransfer: dragged });
    expect(folderRow.getAttribute('data-drop')).toBe('true');
    fireEvent.dragLeave(folderRow);
    expect(folderRow.getAttribute('data-drop')).toBeNull();

    fireEvent.dragOver(folderRow, { dataTransfer: dragged });
    await act(async () => fireEvent.drop(folderRow, { dataTransfer: dragged }));
    await waitFor(() => expect(client.updateEntry).toHaveBeenCalledWith(id, { folder: 'crm/contacts/42/drafts' }));
    expect(updated).toHaveBeenCalledWith([expect.objectContaining({ folder: 'crm/contacts/42/drafts' })]);

    const files = transfer({ files: [new File(['x'], 'dropped.png', { type: 'image/png' })], types: ['Files'] });
    await act(async () => fireEvent.drop(folderRow, { dataTransfer: files }));
    await waitFor(() => expect(client.upload).toHaveBeenCalledWith('crm/contacts/42/drafts', expect.any(File), expect.anything()));

    const refs = transfer({ types: [remoteDragType], data: { [remoteDragType]: JSON.stringify([{ connection: 'c1', id: 'x1' }]) } });
    await act(async () => fireEvent.drop(folderRow, { dataTransfer: refs }));
    await waitFor(() => expect(client.addRemote).toHaveBeenCalledWith('c1', 'x1', 'crm/contacts/42/drafts'));
  });

  it('drags a remote file into a writable folder and respects the data it can read', async () => {
    const client = fakeClient(() =>
      listing({
        folder: { path: 'shared', name: 'shared', label: 'Shared', kind: 'structure', editable: false },
        folders: [{ path: 'shared/brand', name: 'brand', label: 'Brand', kind: 'dynamic', editable: true }],
        entries: [],
        remote: [remote()],
      }),
    );
    vi.mocked(client.addRemote).mockResolvedValue({ entry: entry({ id: 'used', name: 'front.jpg' }), replaced: [] });
    setup({ client, props: { root: 'shared', path: 'shared' } });

    const row = await screen.findByRole('option', { name: /front\.jpg/ });
    const folderRow = screen.getByRole('option', { name: /Brand/ });
    const dragged = transfer();
    fireEvent.dragStart(row, { dataTransfer: dragged });
    expect(dragged.effectAllowed).toBe('copyMove');
    expect(JSON.parse(dragged.getData(remoteDragType))).toEqual([{ connection: '01JCONN0000000000000000001', id: 'DRIVEITEM1' }]);
    await act(async () => fireEvent.drop(folderRow, { dataTransfer: dragged }));
    await waitFor(() => expect(client.addRemote).toHaveBeenCalledWith('01JCONN0000000000000000001', 'DRIVEITEM1', 'shared/brand'));

    const junk = transfer({ types: [remoteDragType], data: { [remoteDragType]: 'not json' } });
    await act(async () => fireEvent.drop(folderRow, { dataTransfer: junk }));
    const wrong = transfer({ types: [remoteDragType], data: { [remoteDragType]: '[{"nope":true}]' } });
    await act(async () => fireEvent.drop(folderRow, { dataTransfer: wrong }));
    const object = transfer({ types: [remoteDragType], data: { [remoteDragType]: '{"connection":"c1"}' } });
    await act(async () => fireEvent.drop(folderRow, { dataTransfer: object }));
    expect(client.addRemote).toHaveBeenCalledTimes(1);
  });

  it('does not start a drag for a fixed folder and ignores an empty drag over it', async () => {
    const client = fakeClient(() => listing({ folders: [{ path: 'crm/contacts/42/fixed', name: 'fixed', label: 'Fixed', kind: 'fixed', editable: false }] }));
    setup({ client });

    const fixed = await screen.findByRole('option', { name: /Fixed/ });
    const empty = transfer();
    fireEvent.dragStart(fixed, { dataTransfer: empty });
    fireEvent.dragOver(fixed, { dataTransfer: empty });
    expect(fixed.getAttribute('data-drop')).toBeNull();

    const row = screen.getByRole('option', { name: /logo\.png/ });
    fireEvent.dragStart(row, { dataTransfer: empty });
    fireEvent.dragEnd(row, { dataTransfer: empty });
    expect(empty.effectAllowed).toBe('move');
  });
});

describe('the keyboard', () => {
  it('moves the focus, opens, and selects', async () => {
    const client = fakeClient(() => listing());
    const opened = vi.fn();
    setup({ client, customization: { on: { opened } } });

    const first = await screen.findByRole('option', { name: /Logos/ });
    const second = screen.getByRole('option', { name: /drafts/ });
    first.focus();
    fireEvent.keyDown(first, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(second);
    fireEvent.keyDown(second, { key: 'ArrowUp' });
    expect(document.activeElement).toBe(first);
    fireEvent.keyDown(first, { key: 'ArrowRight' });
    expect(document.activeElement).toBe(second);
    fireEvent.keyDown(second, { key: 'ArrowLeft' });
    expect(document.activeElement).toBe(first);

    const row = screen.getByRole('option', { name: /logo\.png/ });
    fireEvent.keyDown(row, { key: ' ' });
    expect(row.getAttribute('aria-selected')).toBe('true');
    fireEvent.keyDown(row, { key: 'Enter' });
    expect(opened).toHaveBeenCalledWith(expect.objectContaining({ name: 'logo.png' }));
    expect(await screen.findByRole('dialog', { name: 'logo.png' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Close' }));

    fireEvent.keyDown(first, { key: 'Enter' });
    await waitFor(() => expect(client.list).toHaveBeenLastCalledWith('crm/contacts/42/logos', expect.anything()));
  });

  it('selects all and clears the selection, and leaves text fields alone', async () => {
    const client = fakeClient(() => listing());
    setup({ client });
    const listbox = await screen.findByRole('listbox');

    fireEvent.keyDown(listbox, { key: 'a', ctrlKey: true });
    expect(screen.getAllByRole('option').every((row) => row.getAttribute('aria-selected') === 'true')).toBe(true);

    fireEvent.keyDown(listbox, { key: 'Escape' });
    expect(screen.getAllByRole('option').every((row) => row.getAttribute('aria-selected') === 'false')).toBe(true);

    fireEvent.keyDown(screen.getByRole('option', { name: /logo\.png/ }), { key: 'F2' });
    const input = await screen.findByRole('textbox', { name: 'New name' });
    fireEvent.keyDown(input, { key: 'a', ctrlKey: true });
    expect(screen.getByRole('option', { name: /logo\.png/ }).getAttribute('aria-selected')).toBe('false');
    fireEvent.keyDown(input, { key: 'F2' });
  });
});

describe('the context menu button and its position', () => {
  it('opens from the more button, clamps to the window, and gives focus back', async () => {
    const client = fakeClient(() => listing());
    setup({ client });
    const row = await screen.findByRole('option', { name: /logo\.png/ });

    fireEvent.contextMenu(row, { clientX: 5000, clientY: 5000 });
    expect(screen.getByRole('menu').style.left).toBe('804px');
    fireEvent.pointerDown(document.body);
    await waitFor(() => expect(screen.queryByRole('menu')).toBeNull());
    expect(document.activeElement?.getAttribute('data-key')).toBe(`entry:${id}`);

    fireEvent.click(screen.getByRole('button', { name: 'Actions for logo.png' }));
    expect(screen.getByRole('menu')).toBeTruthy();
    expect(row.getAttribute('aria-selected')).toBe('true');
  });
});

describe('search, empty states, and errors', () => {
  it('searches after the delay and shows that nothing matches', async () => {
    const client = fakeClient(() => listing({ entries: [], folders: [] }));
    setup({ client });

    fireEvent.change(await screen.findByRole('searchbox', { name: 'Search this folder' }), { target: { value: 'nope' } });
    expect(await screen.findByText('Nothing here matches “nope”.')).toBeTruthy();
    expect(client.list).toHaveBeenLastCalledWith(root, expect.objectContaining({ search: 'nope' }));
  });

  it('shows the hint, the read-only text, and the custom empty components', async () => {
    const client = fakeClient(() => mountListing({ entries: [], remote: [], folders: [] }));
    const { view } = setup({ client, props: { root: 'connections', path: 'connections/marketing' } });
    expect(await screen.findByText('There are no files here.')).toBeTruthy();

    view.unmount();
    cleanup();
    const empty = fakeClient(() => listing({ entries: [], folders: [] }));
    setup({
      client: empty,
      customization: {
        components: { Empty: ({ search }) => <p>Nothing for {search || 'anyone'}</p> },
      },
    });
    expect(await screen.findByText('Nothing for anyone')).toBeTruthy();
  });

  it('shows the loading skeletons, then the failure and a retry', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.list).mockImplementationOnce(() => new Promise(() => {}));
    const { view } = setup({ client });
    expect(view.container.querySelectorAll('.cab-skeleton')).toHaveLength(8);

    view.unmount();
    cleanup();
    vi.mocked(client.list).mockRejectedValue(new CabinetError(500, 'The folder is gone.'));
    setup({ client });
    expect(await screen.findByText('The folder is gone.')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(client.list).toHaveBeenCalledTimes(3);
  });

  it('loads again while a copy is pending', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const client = fakeClient(() => listing({ entries: [entry({ sync: { state: 'pending', connection: 'c1', synced_at: null, version: null } })] }));
      setup({ client });
      expect(await screen.findByRole('option', { name: /logo\.png/ })).toBeTruthy();
      await act(async () => {});
      const calls = vi.mocked(client.list).mock.calls.length;
      await act(async () => void vi.advanceTimersByTime(5000));
      await waitFor(() => expect(vi.mocked(client.list).mock.calls.length).toBeGreaterThan(calls));
    } finally {
      vi.useRealTimers();
    }
  });
});

describe('the list view, thumbnails, and badges', () => {
  it('shows the columns of every kind of item in the list view', async () => {
    const client = fakeClient(() => mountListing());
    setup({ client, props: { root: 'connections', path: 'connections/marketing', view: 'list', selectable: 'none' } });

    expect(await screen.findByText('Name')).toBeTruthy();
    expect(screen.getByText('Kind')).toBeTruthy();
    expect(screen.getByText('Size')).toBeTruthy();
    expect(screen.getByText('Added')).toBeTruthy();
    expect(screen.getAllByText('image').length).toBeGreaterThan(0);
    expect(screen.getByText('2.4 MB')).toBeTruthy();
    expect(screen.getByRole('option', { name: /front\.jpg/ }).querySelector('.cab-remote-badge')).toBeTruthy();
  });

  it('switches to the list view from the toolbar', async () => {
    const client = fakeClient(() => listing());
    setup({ client });
    const listbox = await screen.findByRole('listbox');
    expect(listbox.getAttribute('data-view')).toBe('grid');
    fireEvent.click(screen.getByRole('button', { name: 'List' }));
    expect(listbox.getAttribute('data-view')).toBe('list');
  });

  it('falls back to the kind icon when the thumbnail fails, and marks video and remote files', async () => {
    const client = fakeClient(() =>
      listing({
        entries: [
          entry({ id: 'broken', name: 'broken.png', variants: { thumb: '/broken.png' } }),
          entry({ id: 'video', name: 'clip.mp4', kind: 'video', preview: { type: 'none' }, variants: {} }),
        ],
      }),
    );
    const { view } = setup({ client, props: { thumbnail: 'thumb' } });

    await screen.findByRole('option', { name: /broken\.png/ });
    const image = view.container.querySelector<HTMLImageElement>(`.cab-item[data-key="entry:broken"] img`)!;
    expect(image.getAttribute('src')).toBe('/broken.png');
    fireEvent.error(image);
    expect(view.container.querySelector('.cab-item[data-key="entry:broken"] img')).toBeNull();
    expect(view.container.querySelector('.cab-item[data-key="entry:broken"] .cab-kind-icon')).toBeTruthy();
    expect(view.container.querySelector('.cab-play-badge')).toBeTruthy();
  });

  it('marks the mount, feed, editable, and fixed folders', async () => {
    const client = fakeClient(() =>
      listing({
        folders: [
          { path: 'a', name: 'a', label: 'Mounted', kind: 'mount', editable: false },
          { path: 'b', name: 'b', label: 'Feed', kind: 'feed', editable: false },
          { path: 'c', name: 'c', label: 'Writable', kind: 'dynamic', editable: true },
          { path: 'd', name: 'd', label: 'Fixed', kind: 'fixed', editable: false },
        ],
        entries: [],
      }),
    );
    setup({ client });

    expect(await screen.findByTitle('Connected folder')).toBeTruthy();
    expect(screen.getByRole('option', { name: /Feed/ }).querySelector('.cab-folder-icon')).toBeTruthy();
    expect(screen.getByRole('img', { name: 'Fixed folder' })).toBeTruthy();
    expect(screen.getByRole('option', { name: /Writable/ }).querySelector('[role="img"]')).toBeNull();
  });
});

describe('selection and previews', () => {
  it('reports the selected entries and remote files', async () => {
    const client = fakeClient(() => mountListing());
    const selected: unknown[][] = [];
    setup({ client, props: { root: 'connections', path: 'connections/marketing', onSelectionChange: (entries, remote) => selected.push([entries, remote]) } });

    fireEvent.click(await screen.findByRole('option', { name: /front\.jpg/ }));
    await waitFor(() => expect(selected.at(-1)?.[1]).toEqual([expect.objectContaining({ id: 'DRIVEITEM1' })]));

    fireEvent.click(screen.getByRole('option', { name: /banner\.png/ }));
    await waitFor(() => expect(selected.at(-1)?.[0]).toEqual([expect.objectContaining({ name: 'banner.png' })]));
  });

  it('dims the kinds that the folder does not accept and can turn selection off', async () => {
    const first = setup({ client: fakeClient(() => listing()), props: { accept: ['pdf'] } });
    const row = await screen.findByRole('option', { name: /logo\.png/ });
    expect(row.getAttribute('aria-disabled')).toBe('true');
    fireEvent.click(row);
    expect(row.getAttribute('aria-selected')).toBe('false');
    first.view.unmount();
    cleanup();

    const other = fakeClient(() => listing());
    const none = setup({ client: other, props: { selectable: 'none' } });
    expect(screen.getByRole('listbox').getAttribute('aria-multiselectable')).toBe('false');
    fireEvent.click(await screen.findByRole('option', { name: /logo\.png/ }));
    expect(screen.queryByRole('complementary', { name: 'Details' })).toBeNull();
    none.view.unmount();
    cleanup();

    setup({ client: fakeClient(() => listing()), props: { selectable: 'single' } });
    const single = await screen.findByRole('option', { name: /logo\.png/ });
    fireEvent.click(single);
    expect(screen.getByRole('complementary', { name: 'Details' })).toBeTruthy();
  });

  it('previews an entry and a remote file, and lets the app take over', async () => {
    const client = fakeClient(() => mountListing());
    setup({ client, props: { root: 'connections', path: 'connections/marketing' } });

    fireEvent.doubleClick(await screen.findByRole('option', { name: /banner\.png/ }));
    const dialog = await screen.findByRole('dialog', { name: 'banner.png' });
    expect(within(dialog).getByRole('img', { name: 'banner.png' })).toBeTruthy();
    expect(within(dialog).getByRole('link', { name: 'Download' })).toBeTruthy();
    fireEvent.click(within(dialog).getByRole('button', { name: 'Close' }));
    expect(screen.queryByRole('dialog')).toBeNull();

    fireEvent.doubleClick(screen.getByRole('option', { name: /front\.jpg/ }));
    const remoteDialog = await screen.findByRole('dialog', { name: 'front.jpg' });
    expect(within(remoteDialog).getByRole('img', { name: 'front.jpg' })).toBeTruthy();
    fireEvent.click(within(remoteDialog).getByRole('button', { name: 'Close' }));

    cleanup();
    const onOpen = vi.fn();
    const onOpenRemote = vi.fn();
    const opened = vi.fn();
    setup({
      client: fakeClient(() => mountListing()),
      props: { root: 'connections', path: 'connections/marketing', onOpen, onOpenRemote },
      customization: { on: { opened }, slots: { previewToolbar: ({ entry: item }) => <button type="button">Share {item.name}</button> } },
    });
    fireEvent.doubleClick(await screen.findByRole('option', { name: /banner\.png/ }));
    expect(onOpen).toHaveBeenCalledWith(expect.objectContaining({ name: 'banner.png' }));
    expect(opened).toHaveBeenCalledWith(expect.objectContaining({ name: 'banner.png' }));
    expect(screen.queryByRole('dialog')).toBeNull();

    fireEvent.doubleClick(screen.getByRole('option', { name: /front\.jpg/ }));
    expect(onOpenRemote).toHaveBeenCalledWith(expect.objectContaining({ id: 'DRIVEITEM1' }));
  });

  it('adds the preview toolbar of a slot', async () => {
    const client = fakeClient(() => listing());
    setup({ client, customization: { slots: { previewToolbar: ({ entry: item }) => <button type="button">Share {item.name}</button> } } });

    fireEvent.doubleClick(await screen.findByRole('option', { name: /logo\.png/ }));
    const dialog = await screen.findByRole('dialog', { name: 'logo.png' });
    expect(within(dialog).getByRole('button', { name: 'Share logo.png' })).toBeTruthy();
  });
});

describe('client actions', () => {
  it('gives the action the folder, a toast, and the way to open a folder', async () => {
    const client = fakeClient(() => listing());
    setup({
      client,
      customization: {
        actions: [
          {
            name: 'tag',
            label: 'Tag',
            icon: '/tag.svg',
            run: ({ toast, openFolder, folder }) => {
              toast(`Tagged ${folder?.label}`);
              openFolder('crm/contacts/42/drafts');
            },
          },
        ],
      },
    });

    fireEvent.contextMenu(await screen.findByRole('option', { name: /logo\.png/ }));
    clickMenu('Tag');

    expect(await screen.findByText('Tagged Acme Corp')).toBeTruthy();
    await waitFor(() => expect(client.list).toHaveBeenLastCalledWith('crm/contacts/42/drafts', expect.anything()));
  });

  it('reports a client action that throws', async () => {
    const client = fakeClient(() => listing());
    setup({
      client,
      customization: {
        actions: [{ name: 'bad', label: 'Bad', run: () => { throw new Error('The tag failed.'); } }],
      },
    });

    fireEvent.contextMenu(await screen.findByRole('option', { name: /logo\.png/ }));
    clickMenu('Bad');
    expect(await screen.findByText('The tag failed.')).toBeTruthy();
  });
});

describe('the edges of the browser', () => {
  it('reports a delete that the server refuses, and closes the question with Escape', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.deleteEntry).mockRejectedValue(new CabinetError(500, 'The file is locked.'));
    const deleted = vi.fn();
    setup({ client, customization: { on: { deleted } } });

    fireEvent.click(await screen.findByRole('option', { name: /logo\.png/ }));
    fireEvent.keyDown(screen.getByRole('option', { name: /logo\.png/ }), { key: 'Delete' });
    fireEvent.keyDown(screen.getByRole('dialog', { name: 'Delete “logo.png”?' }), { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();

    fireEvent.keyDown(screen.getByRole('option', { name: /logo\.png/ }), { key: 'Delete' });
    fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Delete' }));
    expect(await screen.findByText('The file is locked.')).toBeTruthy();
    expect(deleted).not.toHaveBeenCalled();
  });

  it('asks about a whole selection', async () => {
    const client = fakeClient(() => listing({ entries: [entry({ id: 'a', name: 'a.png' }), entry({ id: 'b', name: 'b.png' })] }));
    setup({ client });

    fireEvent.click(await screen.findByRole('option', { name: /a\.png/ }));
    fireEvent.click(screen.getByRole('option', { name: /b\.png/ }), { ctrlKey: true });
    fireEvent.keyDown(screen.getByRole('option', { name: /b\.png/ }), { key: 'Delete' });

    expect(await screen.findByRole('dialog', { name: 'Delete 2 items?' })).toBeTruthy();
  });

  it('keeps the browser inside its root', async () => {
    const client = fakeClient(() => listing());
    setup({ client, props: { path: 'somewhere/else' } });
    await waitFor(() => expect(client.list).toHaveBeenCalledWith('crm/contacts/42', expect.anything()));
  });

  it('renders the toolbar start and reports the selection to the provider', async () => {
    const client = fakeClient(() => listing());
    const changed = vi.fn();
    setup({
      client,
      customization: {
        slots: { toolbarStart: ({ folder }) => <span>Start {folder?.label}</span> },
        on: { selectionChanged: changed },
      },
    });

    expect(await screen.findByText('Start Acme Corp')).toBeTruthy();
    fireEvent.click(screen.getByRole('option', { name: /logo\.png/ }));
    await waitFor(() => expect(changed).toHaveBeenCalledWith([expect.objectContaining({ name: 'logo.png' })], []));
  });

  it('dims a remote file that the folder does not accept, and clears the selection on the empty space', async () => {
    const client = fakeClient(() => mountListing());
    setup({ client, props: { root: 'connections', path: 'connections/marketing', accept: ['pdf'] } });

    const row = await screen.findByRole('option', { name: /front\.jpg/ });
    expect(row.getAttribute('aria-disabled')).toBe('true');

    cleanup();
    const entries = fakeClient(() => listing());
    setup({ client: entries });
    const logo = await screen.findByRole('option', { name: /logo\.png/ });
    fireEvent.click(logo);
    expect(logo.getAttribute('aria-selected')).toBe('true');
    fireEvent.click(screen.getByRole('listbox'));
    expect(logo.getAttribute('aria-selected')).toBe('false');
  });

  it('keeps the empty columns of an item without a size or a date', async () => {
    const client = fakeClient(() =>
      listing({
        folder: { path: 'shared', name: 'shared', label: 'Shared', kind: 'structure', editable: false },
        folders: [],
        entries: [entry({ size: null })],
        remote: [remote({ size: null, modified: null, entry_id: null })],
      }),
    );
    setup({ client, props: { root: 'shared', path: 'shared', view: 'list' } });

    const entryRow = await screen.findByRole('option', { name: /logo\.png/ });
    expect(entryRow.querySelector('.cab-col-size')?.textContent).toBe('');
    const remoteRow = screen.getByRole('option', { name: /front\.jpg/ });
    expect(remoteRow.querySelector('.cab-col-size')?.textContent).toBe('');
    expect(remoteRow.querySelector('.cab-col-date')?.textContent).toBe('');
  });

  it('renders a custom tile with a footer and keeps the clicks of the rename field to itself', async () => {
    const client = fakeClient(() => listing());
    setup({
      client,
      customization: {
        components: {
          Tile: ({ name, thumbnail, footer, onMore }) => (
            <div className="my-tile" role="option" aria-label={name} tabIndex={0}>
              {thumbnail && <img src={thumbnail} alt="" />}
              {footer}
              <button type="button" onClick={onMore}>
                More
              </button>
            </div>
          ),
        },
        slots: { tileFooter: ({ item }) => <span>Foot {item.type}</span> },
      },
    });

    expect(await screen.findByText('Foot entry')).toBeTruthy();
    expect(document.querySelector('.my-tile')).toBeTruthy();

    cleanup();
    setup({ client: fakeClient(() => listing()) });
    fireEvent.keyDown(await screen.findByRole('option', { name: /logo\.png/ }), { key: 'F2' });
    const input = await screen.findByRole('textbox', { name: 'New name' });
    fireEvent.click(input);
    fireEvent.doubleClick(input);
    expect(screen.getByRole('textbox', { name: 'New name' })).toBeTruthy();
    fireEvent.change(input, { target: { value: 'logo.png' } });
    await act(async () => {
      input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
      input.dispatchEvent(new FocusEvent('blur'));
    });
    expect(client.updateEntry).not.toHaveBeenCalled();
  });
});

describe('the folder behind an open question', () => {
  it('does not report a failure of a folder that the browser has left, and keeps the open menu', async () => {
    const client = fakeClient(() => listing());
    const failed = vi.fn();
    const { view } = setup({ client, customization: { on: { error: failed } } });

    fireEvent.contextMenu(await screen.findByRole('option', { name: /logo\.png/ }));
    expect(screen.getByRole('menu')).toBeTruthy();

    vi.mocked(client.list).mockRejectedValue(new CabinetError(500, 'The old folder is gone.'));
    view.rerender(
      <CabinetProvider client={client}>
        <FileBrowser root={root} path="crm/contacts/42/logos" />
      </CabinetProvider>,
    );

    expect(screen.getByRole('menu')).toBeTruthy();
    expect(await screen.findByText('The old folder is gone.')).toBeTruthy();
    expect(failed).not.toHaveBeenCalled();
  });

  it('reports a failure that repeats on the folder the user still sees', async () => {
    const client = fakeClient(() => listing());
    const failed = vi.fn();
    setup({ client, customization: { on: { error: failed } } });
    await screen.findByRole('option', { name: /logo\.png/ });

    vi.mocked(client.list).mockRejectedValue(new CabinetError(500, 'It broke.'));
    fireEvent.paste(screen.getByRole('listbox'), { clipboardData: { files: [], getData: () => 'https://acme.example/docs' } });

    expect(await screen.findByText('It broke.')).toBeTruthy();
    expect(failed).toHaveBeenCalledWith(expect.objectContaining({ message: 'It broke.' }));
  });

  it('puts the footer slot on the built-in tile', async () => {
    const client = fakeClient(() => listing());
    const { view } = setup({ client, customization: { slots: { tileFooter: ({ item }) => <span>Foot {item.type}</span> } } });

    expect(await screen.findByText('Foot entry')).toBeTruthy();
    expect(view.container.querySelectorAll('.cab-tile-footer')).toHaveLength(3);
  });
});
