import { act, cleanup, fireEvent, render, renderHook, screen, waitFor, within } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ActionDialog, type DialogSpec } from '../src/browser/ActionDialog';
import { Breadcrumbs } from '../src/browser/Breadcrumbs';
import { ContextMenu, type MenuAction } from '../src/browser/ContextMenu';
import { DetailsPanel } from '../src/browser/DetailsPanel';
import { FolderSelect } from '../src/browser/FolderSelect';
import { entryItem } from '../src/browser/items';
import { ItemView } from '../src/browser/ItemView';
import { RemotePreview } from '../src/browser/RemotePreview';
import { SyncBadge } from '../src/browser/SyncBadge';
import { Toasts, useToasts } from '../src/browser/Toasts';
import { Toolbar } from '../src/browser/Toolbar';
import { UploadsTray } from '../src/browser/UploadsTray';
import { CabinetError } from '../src/client';
import { CabinetProvider } from '../src/context';
import type { UploadItem } from '../src/hooks';
import { Modal } from '../src/Modal';
import type { EntryDetails, Rules } from '../src/types';
import { entry, fakeClient, listing, remote } from './fixtures';

afterEach(cleanup);

describe('Modal', () => {
  it('closes on Escape and on a click on the backdrop', () => {
    const onClose = vi.fn();
    const { container } = render(
      <Modal open onClose={onClose} title="Facts" footer={<button type="button">Save</button>}>
        <p>Body</p>
      </Modal>,
    );

    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
    expect(onClose).toHaveBeenCalledOnce();

    fireEvent.mouseDown(container.ownerDocument.querySelector('.cab-modal-backdrop')!);
    expect(onClose).toHaveBeenCalledTimes(2);
    expect(screen.getByText('Save')).toBeTruthy();
  });

  it('keeps Tab inside the dialog', () => {
    render(
      <Modal open onClose={() => {}} title="Two">
        <button type="button" data-autofocus>
          First
        </button>
        <button type="button">Last</button>
      </Modal>,
    );
    const dialog = screen.getByRole('dialog');
    const first = screen.getByRole('button', { name: 'First' });
    const last = screen.getByRole('button', { name: 'Last' });
    const close = screen.getByRole('button', { name: 'Close' });

    expect(document.activeElement).toBe(first);
    last.focus();
    fireEvent.keyDown(dialog, { key: 'Tab' });
    expect(document.activeElement).toBe(close);

    close.focus();
    fireEvent.keyDown(dialog, { key: 'Tab', shiftKey: true });
    expect(document.activeElement).toBe(last);
  });

  it('does not trap Tab when there is nothing to focus, and follows the provider theme', () => {
    const { container } = render(
      <CabinetProvider client={fakeClient(() => listing())} theme="dark">
        <Modal open onClose={() => {}} title="Empty">
          <p>Only text</p>
        </Modal>
      </CabinetProvider>,
    );
    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Tab' });
    expect(container.ownerDocument.querySelector('.cab-modal-backdrop')?.getAttribute('data-theme')).toBe('dark');
    expect(container.ownerDocument.querySelector('.cab-modal')?.getAttribute('role')).toBe('dialog');
  });

  it('wraps Shift+Tab around when the dialog itself holds the focus', () => {
    render(
      <Modal open onClose={() => {}} title="Edge">
        <button type="button">Only</button>
      </Modal>,
    );
    const dialog = screen.getByRole('dialog');
    dialog.focus();
    fireEvent.keyDown(dialog, { key: 'Tab', shiftKey: true });
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Only' }));
  });

  it('gives focus back and renders nothing while closed', () => {
    const trigger = document.createElement('button');
    document.body.append(trigger);
    trigger.focus();
    const { rerender, container } = render(
      <Modal open onClose={() => {}} title="Open">
        <button type="button">In</button>
      </Modal>,
    );
    expect(screen.getByRole('dialog')).toBeTruthy();

    rerender(
      <Modal open={false} onClose={() => {}} title="Open">
        <button type="button">In</button>
      </Modal>,
    );
    expect(container.querySelector('.cab-modal')).toBeNull();
    expect(document.activeElement).toBe(trigger);
    trigger.remove();
  });
});

describe('Breadcrumbs', () => {
  it('shows the files label for a crumb without one, and takes drops on the others', () => {
    const navigate = vi.fn();
    const drop = { onDragOver: vi.fn(), onDragLeave: vi.fn(), onDrop: vi.fn() };
    render(
      <Breadcrumbs
        crumbs={[
          { path: '', label: '' },
          { path: 'contacts', label: 'Contacts' },
          { path: 'contacts/1', label: 'Acme Corp' },
        ]}
        dropTarget="contacts"
        onNavigate={navigate}
        dropHandlers={() => drop}
      />,
    );

    expect(screen.getByRole('button', { name: 'Files' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Acme Corp' }).getAttribute('aria-current')).toBe('location');
    expect(screen.getByRole('button', { name: 'Contacts' }).getAttribute('data-drop')).toBe('true');

    fireEvent.dragOver(screen.getByRole('button', { name: 'Contacts' }));
    expect(drop.onDragOver).toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Contacts' }));
    expect(navigate).toHaveBeenCalledWith('contacts');
  });
});

describe('FolderSelect', () => {
  it('opens folders, goes up the crumbs, and hides the read-only ones', async () => {
    const onChange = vi.fn();
    const client = fakeClient(() =>
      listing({
        breadcrumbs: [
          { path: '', label: '' },
          { path: 'contacts', label: 'Contacts' },
          { path: 'contacts/1', label: 'Acme Corp' },
        ],
        folders: [
          { path: 'contacts/1/logos', name: 'logos', label: 'Logos', kind: 'dynamic', editable: true },
          { path: 'contacts/1/brand', name: 'brand', label: 'Brand', kind: 'fixed', editable: false },
          { path: 'mounts', name: 'mounts', label: 'Mounts', kind: 'mount', editable: false },
        ],
        folder: { path: 'contacts/1', name: '1', label: 'Acme Corp', kind: 'model', editable: false },
      }),
    );
    render(
      <CabinetProvider client={client}>
        <FolderSelect value="contacts/1" onChange={onChange} root="" label="Folder" />
      </CabinetProvider>,
    );

    fireEvent.click(await screen.findByRole('button', { name: /Logos/ }));
    expect(onChange).toHaveBeenCalledWith('contacts/1/logos');
    expect(screen.getByRole('button', { name: /Brand/ })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Mounts/ })).toBeNull();
    expect(screen.getByRole('button', { name: 'Files' })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Contacts' }));
    expect(onChange).toHaveBeenCalledWith('contacts');
  });

  it('says when there are no folders', async () => {
    const client = fakeClient(() => listing({ folders: [] }));
    render(
      <CabinetProvider client={client}>
        <FolderSelect value="crm/contacts/42" onChange={() => {}} root="" label="Folder" />
      </CabinetProvider>,
    );

    expect(await screen.findByText('This folder has no subfolders.')).toBeTruthy();
  });
});

describe('SyncBadge', () => {
  it('shows the states that need attention and nothing for a ready copy', () => {
    const { container } = render(
      <>
        <SyncBadge state="ready" />
        <SyncBadge state="pending" />
        <SyncBadge state="missing" />
        <SyncBadge state="failed" />
      </>,
    );
    expect(screen.getAllByRole('img')).toHaveLength(3);
    expect(container.querySelector('[data-state="failed"]')?.getAttribute('title')).toBe('Sync failed');
  });
});

describe('Toasts', () => {
  it('dismisses a toast with its button', () => {
    const dismiss = vi.fn();
    render(<Toasts toasts={[{ id: 4, message: 'Saved.', tone: 'info' }]} onDismiss={dismiss} />);

    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    expect(dismiss).toHaveBeenCalledWith(4);
  });

  it('forgets a toast by itself, and stops its timers on unmount', () => {
    vi.useFakeTimers();
    try {
      const { result, unmount } = renderHook(() => useToasts());
      act(() => result.current.push('The upload failed.'));
      expect(result.current.toasts[0]).toMatchObject({ message: 'The upload failed.', tone: 'error' });

      act(() => void vi.advanceTimersByTime(8000));
      expect(result.current.toasts).toHaveLength(0);

      act(() => result.current.push('Still here', 'info'));
      unmount();
      act(() => void vi.advanceTimersByTime(8000));
      expect(vi.getTimerCount()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe('UploadsTray', () => {
  const item = (overrides: Partial<UploadItem>): UploadItem => ({
    id: 1,
    name: 'logo.png',
    size: 10,
    folder: 'logos',
    progress: 0.5,
    status: 'uploading',
    error: null,
    entry: null,
    cancel: vi.fn(),
    ...overrides,
  });

  it('shows nothing without uploads', () => {
    const { container } = render(<UploadsTray uploads={[]} onClear={() => {}} />);
    expect(container.firstChild).toBeNull();
  });

  it('shows the progress, the states, and the cancel and clear buttons', () => {
    const cancel = vi.fn();
    const clear = vi.fn();
    render(
      <UploadsTray
        uploads={[
          item({ id: 1, name: 'a.png', cancel }),
          item({ id: 2, name: 'b.png', status: 'done' }),
          item({ id: 3, name: 'c.png', status: 'canceled' }),
          item({ id: 4, name: 'd.png', status: 'failed', error: 'The folder is full.' }),
          item({ id: 5, name: 'e.png', status: 'failed' }),
        ]}
        onClear={clear}
      />,
    );

    expect(screen.getByRole('progressbar', { name: 'Uploading a.png' }).getAttribute('value')).toBe('0.5');
    expect(screen.getByText('Done')).toBeTruthy();
    expect(screen.getByText('Canceled')).toBeTruthy();
    expect(screen.getByText('The folder is full.')).toBeTruthy();
    expect(screen.getByText('Failed')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Cancel a.png' }));
    expect(cancel).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole('button', { name: 'Clear' }));
    expect(clear).toHaveBeenCalledOnce();
  });

  it('offers no clear button while every upload runs', () => {
    render(<UploadsTray uploads={[item({})]} onClear={() => {}} />);
    expect(screen.queryByRole('button', { name: 'Clear' })).toBeNull();
  });
});

describe('RemotePreview', () => {
  it('shows the provider thumbnail, the facts, and the original link', () => {
    render(<RemotePreview item={remote()} />);

    expect(screen.getByRole('img', { name: 'front.jpg' }).getAttribute('src')).toBe(remote().thumbnail_url);
    expect(screen.getByText(/image · 2\.4 MB/)).toBeTruthy();
    expect(screen.getByRole('link', { name: /Open original/ }).getAttribute('href')).toBe('https://acme.sharepoint.example/front.jpg');
  });

  it('falls back to the kind icon, and leaves out an unsafe link', () => {
    const { container } = render(<RemotePreview item={remote({ thumbnail_url: null, web_url: 'javascript:alert(1)', size: null, modified: null })} />);
    expect(container.querySelector('svg')).toBeTruthy();
    expect(screen.queryByRole('link')).toBeNull();
  });
});

describe('DetailsPanel', () => {
  it('shows the sync state, the original, and the references', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.entry).mockResolvedValue({
      entry: entry(),
      references: [
        { model_type: 'listing', model_key: '7', role: 'cover', position: 0, title: null, url: null },
        { model_type: 'listing', model_key: '8', role: 'gallery', position: 1, title: null, url: 'javascript:alert(1)' },
      ],
    });
    render(
      <CabinetProvider client={client}>
        <DetailsPanel
          entry={entry({
            sync: { state: 'ready', connection: 'c1', synced_at: '2026-12-10T09:00:00Z', version: 'v1' },
            info: { title: null, author: null, thumbnail: null, duration: null, url: 'https://acme.example/logo.png' },
          })}
        />
      </CabinetProvider>,
    );

    expect(screen.getAllByText('Synced')).toHaveLength(2);
    expect(screen.getByRole('link', { name: 'Open original' }).getAttribute('href')).toBe('https://acme.example/logo.png');

    const references = await screen.findByRole('list');
    expect(within(references).getByText('listing 7')).toBeTruthy();
    expect(within(references).getByText('gallery')).toBeTruthy();
    expect(references.querySelectorAll('a')).toHaveLength(0);
  });

  it('shows the top slot and works without references', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.entry).mockResolvedValue({ entry: entry() } as unknown as EntryDetails);
    render(
      <CabinetProvider client={client} slots={{ detailsTop: ({ entry: item, details }) => <p>Top {item.name} {details === null ? 'loading' : 'ready'}</p> }}>
        <DetailsPanel entry={entry()} />
      </CabinetProvider>,
    );

    expect(await screen.findByText('Top logo.png ready')).toBeTruthy();
    expect(screen.queryByText('Used in')).toBeNull();
  });
});

describe('Toolbar', () => {
  const props = {
    rules: null,
    readOnly: false,
    search: '',
    view: 'grid' as const,
    onSearch: vi.fn(),
    onView: vi.fn(),
    onNewFolder: vi.fn(),
    onUpload: vi.fn(),
    onAddLink: vi.fn(async () => true),
  };

  const rules = (overrides: Partial<Rules>): Rules => ({ accepts: [], sources: [], max_bytes: null, single: false, variants: [], ...overrides });

  it('uploads the files that the input gives it', () => {
    const onUpload = vi.fn();
    const onNewFolder = vi.fn();
    const { container } = render(
      <Toolbar {...props} rules={rules({ accepts: ['image'], single: true })} onUpload={onUpload} onNewFolder={onNewFolder} />,
    );

    const input = container.querySelector<HTMLInputElement>('input[type="file"]')!;
    expect(input.accept).toBe('image/*');
    expect(input.multiple).toBe(false);

    const file = new File(['png'], 'logo.png', { type: 'image/png' });
    fireEvent.change(input, { target: { files: [file] } });
    expect(onUpload).toHaveBeenCalledWith([file]);

    fireEvent.click(screen.getByRole('button', { name: /Upload/ }));
    fireEvent.click(screen.getByRole('button', { name: /New folder/ }));
    expect(onNewFolder).toHaveBeenCalledOnce();
    expect(onUpload).toHaveBeenCalledOnce();
  });

  it('hides the write tools in a read-only folder and when the rules do not allow them', () => {
    const { rerender } = render(<Toolbar {...props} readOnly />);
    expect(screen.queryByRole('button', { name: /New folder/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /Upload/ })).toBeNull();
    expect(screen.queryByRole('button', { name: /Add link/ })).toBeNull();
    expect(screen.getByRole('searchbox', { name: 'Search this folder' })).toBeTruthy();

    rerender(<Toolbar {...props} rules={rules({ accepts: ['link'], sources: ['graph'] })} />);
    expect(screen.queryByRole('button', { name: /Upload/ })).toBeNull();
    expect(screen.getByRole('button', { name: /Add link/ })).toBeTruthy();

    rerender(<Toolbar {...props} rules={rules({ accepts: ['image'], sources: ['disk'] })} />);
    expect(screen.getByRole('button', { name: /Upload/ })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /Add link/ })).toBeNull();

    rerender(<Toolbar {...props} rules={rules({ accepts: ['image'] })} start={<span>Start</span>} end={<span>End</span>} />);
    expect(screen.getByText('Start')).toBeTruthy();
    expect(screen.getByText('End')).toBeTruthy();
  });

  it('switches the view and searches', () => {
    const onView = vi.fn();
    const onSearch = vi.fn();
    render(<Toolbar {...props} onView={onView} onSearch={onSearch} />);
    fireEvent.click(screen.getByRole('button', { name: 'List' }));
    expect(onView).toHaveBeenCalledWith('list');
    fireEvent.click(screen.getByRole('button', { name: 'Grid' }));
    expect(onView).toHaveBeenCalledWith('grid');
    fireEvent.change(screen.getByRole('searchbox', { name: 'Search this folder' }), { target: { value: 'logo' } });
    expect(onSearch).toHaveBeenCalledWith('logo');
  });

  it('adds a link from the field, and keeps the field open when the server refuses it', async () => {
    const onAddLink = vi.fn(async (url: string) => url.includes('acme'));
    render(<Toolbar {...props} onAddLink={onAddLink} />);

    fireEvent.click(screen.getByRole('button', { name: /Add link/ }));
    expect(screen.getByRole('button', { name: /Add link/ }).getAttribute('aria-expanded')).toBe('true');
    fireEvent.submit(screen.getByRole('button', { name: 'Add' }));
    expect(onAddLink).not.toHaveBeenCalled();
    const field = screen.getByRole('textbox', { name: 'Link to add' });
    expect(screen.getByRole('button', { name: 'Add' })).toHaveProperty('disabled', true);

    fireEvent.keyDown(field, { key: 'a' });
    fireEvent.change(field, { target: { value: 'https://globex.example' } });
    fireEvent.submit(screen.getByRole('button', { name: 'Add' }));
    await waitFor(() => expect(onAddLink).toHaveBeenCalledWith('https://globex.example'));
    expect(screen.getByRole('textbox', { name: 'Link to add' })).toBeTruthy();

    fireEvent.change(field, { target: { value: 'https://acme.example/offer.pdf' } });
    fireEvent.submit(screen.getByRole('button', { name: 'Add' }));
    await waitFor(() => expect(screen.queryByRole('textbox', { name: 'Link to add' })).toBeNull());

    fireEvent.click(screen.getByRole('button', { name: /Add link/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(screen.queryByRole('textbox', { name: 'Link to add' })).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: /Add link/ }));
    fireEvent.keyDown(screen.getByRole('textbox', { name: 'Link to add' }), { key: 'Escape' });
    expect(screen.queryByRole('textbox', { name: 'Link to add' })).toBeNull();
  });
});

describe('ContextMenu', () => {
  const actions: MenuAction[] = [
    { name: 'open', label: 'Open', icon: 'play' },
    { name: 'online', label: 'Open original', href: 'https://acme.example/logo.png', download: 'logo.png' },
    { name: 'delete', label: 'Delete', danger: true, group: 'danger' },
    { name: 'last', label: 'Last', group: 'danger' },
  ];

  it('focuses the first item and moves through the items with the keys', () => {
    render(<ContextMenu x={10} y={20} label="logo.png" actions={actions} onClose={() => {}} />);
    const items = screen.getAllByRole('menuitem');
    expect(document.activeElement).toBe(items[0]);

    fireEvent.keyDown(screen.getByRole('menu'), { key: 'ArrowDown' });
    expect(document.activeElement).toBe(items[1]);
    fireEvent.keyDown(screen.getByRole('menu'), { key: 'ArrowUp' });
    expect(document.activeElement).toBe(items[0]);
    fireEvent.keyDown(screen.getByRole('menu'), { key: 'End' });
    expect(document.activeElement).toBe(items[3]);
    fireEvent.keyDown(screen.getByRole('menu'), { key: 'Home' });
    expect(document.activeElement).toBe(items[0]);

    expect(screen.getAllByRole('separator')).toHaveLength(1);
    expect(screen.getByRole('menuitem', { name: 'Delete' }).className).toContain('cab-danger');
    expect(screen.getByRole('menuitem', { name: 'Open original' }).getAttribute('download')).toBe('logo.png');
    expect(screen.getByRole('menu').style.left).toBe('10px');
  });

  it('closes on Escape, Tab, a click outside, and a resize', () => {
    const onClose = vi.fn();
    render(<ContextMenu x={0} y={0} label="logo.png" actions={actions} onClose={onClose} />);

    fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
    fireEvent.keyDown(screen.getByRole('menu'), { key: 'Tab' });
    expect(onClose).toHaveBeenCalledTimes(2);

    fireEvent.pointerDown(document.body);
    expect(onClose).toHaveBeenCalledTimes(3);
    fireEvent.pointerDown(screen.getByRole('menu'));
    expect(onClose).toHaveBeenCalledTimes(3);

    window.dispatchEvent(new Event('resize'));
    expect(onClose).toHaveBeenCalledTimes(4);
    window.dispatchEvent(new Event('blur'));
    expect(onClose).toHaveBeenCalledTimes(5);
  });

  it('runs an action and closes, and closes on a link', () => {
    const onClose = vi.fn();
    const onSelect = vi.fn();
    render(
      <ContextMenu
        x={0}
        y={0}
        label="logo.png"
        actions={[
          { name: 'open', label: 'Open', onSelect },
          { name: 'online', label: 'Open original', href: '/x' },
        ]}
        onClose={onClose}
      />,
    );

    fireEvent.click(screen.getByRole('menuitem', { name: 'Open' }));
    expect(onClose).toHaveBeenCalledOnce();
    expect(onSelect).toHaveBeenCalledOnce();

    fireEvent.click(screen.getByRole('menuitem', { name: 'Open original' }));
    expect(onClose).toHaveBeenCalledTimes(2);
  });
});

describe('ActionDialog', () => {
  const spec = (overrides: Partial<DialogSpec>): DialogSpec => ({
    title: 'Send to client',
    confirm: null,
    inputs: [{ name: 'note', label: 'Note', type: 'text' }],
    danger: false,
    submit: 'Send',
    initial: {},
    run: vi.fn(async () => {}),
    ...overrides,
  });

  it('renders nothing without a spec', () => {
    const { container } = render(<ActionDialog spec={null} root="" onClose={() => {}} />);
    expect(container.querySelector('.cab-modal')).toBeNull();
  });

  it('asks the question, runs the input, and closes on success', async () => {
    const run = vi.fn(async () => {});
    render(<ActionDialog spec={spec({ confirm: 'Send the file?', run, initial: { note: 'start' } })} root="" onClose={() => {}} />);

    expect(screen.getByText('Send the file?')).toBeTruthy();
    fireEvent.change(screen.getByLabelText('Note'), { target: { value: 'portal' } });
    fireEvent.submit(screen.getByRole('button', { name: 'Send' }));
    await waitFor(() => expect(run).toHaveBeenCalledWith({ note: 'portal' }));
  });

  it('keeps a failure in the dialog with the field message', async () => {
    const onError = vi.fn();
    const run = vi.fn(async () => {
      throw new CabinetError(422, 'The input is not valid.', { note: ['Write a note.'] });
    });
    render(<ActionDialog spec={spec({ run })} root="" onClose={() => {}} onError={onError} />);

    fireEvent.submit(screen.getByRole('button', { name: 'Send' }));
    expect(await screen.findByText('Write a note.')).toBeTruthy();
    expect(onError).toHaveBeenCalled();
    expect(screen.getByRole('dialog')).toBeTruthy();
  });

  it('shows a failure without field messages as an alert', async () => {
    const run = vi.fn(async () => {
      throw new Error('The server is down.');
    });
    render(<ActionDialog spec={spec({ run })} root="" onClose={() => {}} />);

    fireEvent.submit(screen.getByRole('button', { name: 'Send' }));
    expect(await screen.findByRole('alert')).toHaveProperty('textContent', 'The server is down.');
  });

  it('renders a textarea and a select', () => {
    render(
      <ActionDialog
        spec={spec({
          inputs: [
            { name: 'body', label: 'Message', type: 'textarea' },
            { name: 'channel', label: 'Channel', type: 'select', options: [{ value: 'mail', label: 'Mail' }] },
          ],
        })}
        root=""
        onClose={() => {}}
      />,
    );

    fireEvent.change(screen.getByLabelText('Message'), { target: { value: 'Hello' } });
    expect(screen.getByLabelText('Message')).toHaveProperty('value', 'Hello');
    expect(screen.getByLabelText('Channel')).toHaveProperty('value', 'mail');
  });

  it('renders a taken field of a spec without start values, a dangerous submit, and a select without options', () => {
    const first = spec({ title: 'Switch', inputs: [{ name: 'channel', label: 'Channel', type: 'select' }] });
    const client = fakeClient(() => listing());
    const { rerender } = render(
      <CabinetProvider client={client}>
        <ActionDialog spec={first} root="crm" onClose={() => {}} />
      </CabinetProvider>,
    );
    expect(screen.getByLabelText('Channel')).toHaveProperty('value', '');
    fireEvent.submit(screen.getByRole('button', { name: 'Send' }));

    rerender(
      <CabinetProvider client={client}>
        <ActionDialog
          spec={spec({
            title: 'Switch',
            danger: true,
            inputs: [{ name: 'target', label: 'Target', type: 'folder' }],
          })}
          root="crm"
          onClose={() => {}}
        />
      </CabinetProvider>,
    );
    expect(screen.getByRole('button', { name: 'Send' }).className).toContain('cab-button-danger');
    expect(screen.getByRole('group', { name: 'Target' })).toBeTruthy();

    rerender(
      <CabinetProvider client={client}>
        <ActionDialog
          spec={spec({
            title: 'Switch',
            inputs: [{ name: 'channel', label: 'Channel', type: 'select', options: [{ value: 'mail', label: 'Mail' }] }],
          })}
          root="crm"
          onClose={() => {}}
        />
      </CabinetProvider>,
    );
    expect(within(screen.getByLabelText('Channel')).getByRole('option', { name: 'Mail' })).toBeTruthy();
  });

  it('takes a field that the start values do not know', async () => {
    const client = fakeClient(() => listing());
    const { rerender } = render(
      <CabinetProvider client={client}>
        <ActionDialog spec={spec({ title: 'Again', inputs: [{ name: 'one', label: 'One', type: 'text' }] })} root="crm" onClose={() => {}} />
      </CabinetProvider>,
    );
    fireEvent.change(screen.getByLabelText('One'), { target: { value: 'first' } });

    rerender(
      <CabinetProvider client={client}>
        <ActionDialog spec={spec({ title: 'Again', inputs: [{ name: 'two', label: 'Two', type: 'text' }] })} root="crm" onClose={() => {}} />
      </CabinetProvider>,
    );
    expect(screen.getByLabelText('Two')).toHaveProperty('value', '');
  });

  it('closes through the cancel button', () => {
    const onClose = vi.fn();
    render(<ActionDialog spec={spec({})} root="" onClose={onClose} />);
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onClose).toHaveBeenCalledOnce();
  });
});


describe('ItemView', () => {
  it('calls the rename only once, even when the app keeps the field open', async () => {
    const onRename = vi.fn();
    function Harness() {
      const [renaming] = useState(true);
      return (
        <ItemView
          item={entryItem(entry())}
          view="grid"
          thumbnail={undefined}
          selected={false}
          disabled={false}
          renaming={renaming}
          dropping={false}
          events={{}}
          onMore={() => {}}
          onRename={onRename}
        />
      );
    }
    render(
      <CabinetProvider client={fakeClient(() => listing())}>
        <Harness />
      </CabinetProvider>,
    );

    const input = screen.getByRole('textbox', { name: 'New name' });
    fireEvent.change(input, { target: { value: 'acme.png' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.blur(input);
    expect(onRename).toHaveBeenCalledOnce();
    expect(onRename).toHaveBeenCalledWith('acme.png');
  });
});
