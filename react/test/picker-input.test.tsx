import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { type ComponentProps, useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CabinetError } from '../src/client';
import { CabinetProvider } from '../src/context';
import { FileInput } from '../src/FileInput';
import { FilePicker } from '../src/FilePicker';
import type { EntryData } from '../src/types';
import { entry, fakeClient, listing, mountListing } from './fixtures';

afterEach(cleanup);

const first = entry({ id: 'a', name: 'a.png' });
const second = entry({ id: 'b', name: 'b.png' });
const third = entry({ id: 'c', name: 'c.png' });

function rootListing(entries: EntryData[]) {
  return (path: string) =>
    listing({
      folder: { path, name: path, label: path === '' ? 'Files' : path, kind: 'structure', editable: false },
      breadcrumbs: [{ path: '', label: 'Files' }],
      folders: [],
      entries,
    });
}

function transfer(): DataTransfer {
  const data: Record<string, string> = {};
  return {
    files: [],
    types: [],
    effectAllowed: 'none',
    dropEffect: 'none',
    setData: (type: string, value: string) => (data[type] = value),
    getData: (type: string) => data[type] ?? '',
  } as unknown as DataTransfer;
}

function Field({ initial, ...rest }: { initial?: EntryData[] } & Omit<ComponentProps<typeof FileInput>, 'value' | 'onChange'>) {
  const [value, setValue] = useState(initial ?? []);
  return <FileInput name="gallery" label="Gallery" {...rest} value={value} onChange={setValue} />;
}

const cards = () => screen.getAllByRole('listitem').map((card) => card.getAttribute('aria-label'));

describe('FileInput', () => {
  it('reorders the cards with Alt and the arrow keys', () => {
    const client = fakeClient(() => listing());
    render(
      <CabinetProvider client={client}>
        <Field initial={[first, second, third]} />
      </CabinetProvider>,
    );
    expect(cards()).toEqual(['a.png', 'b.png', 'c.png']);

    fireEvent.keyDown(screen.getByRole('listitem', { name: 'a.png' }), { key: 'ArrowDown', altKey: true });
    expect(cards()).toEqual(['b.png', 'a.png', 'c.png']);
    fireEvent.keyDown(screen.getByRole('listitem', { name: 'a.png' }), { key: 'ArrowUp', altKey: true });
    expect(cards()).toEqual(['a.png', 'b.png', 'c.png']);

    fireEvent.keyDown(screen.getByRole('listitem', { name: 'a.png' }), { key: 'ArrowLeft', altKey: true });
    fireEvent.keyDown(screen.getByRole('listitem', { name: 'c.png' }), { key: 'ArrowDown', altKey: true });
    fireEvent.keyDown(screen.getByRole('listitem', { name: 'c.png' }), { key: 'ArrowDown', altKey: true });
    fireEvent.keyDown(screen.getByRole('listitem', { name: 'a.png' }), { key: 'x', altKey: true });
    fireEvent.keyDown(screen.getByRole('listitem', { name: 'a.png' }), { key: 'ArrowDown' });
    expect(cards()).toEqual(['a.png', 'b.png', 'c.png']);
  });

  it('reorders the cards by dragging them', () => {
    const client = fakeClient(() => listing());
    render(
      <CabinetProvider client={client}>
        <Field initial={[first, second]} />
      </CabinetProvider>,
    );
    const dragged = transfer();

    fireEvent.dragStart(screen.getByRole('listitem', { name: 'a.png' }), { dataTransfer: dragged });
    expect(dragged.effectAllowed).toBe('move');
    expect(dragged.getData('text/plain')).toBe('a.png');
    fireEvent.dragOver(screen.getByRole('listitem', { name: 'b.png' }), { dataTransfer: dragged });
    fireEvent.drop(screen.getByRole('listitem', { name: 'b.png' }), { dataTransfer: dragged });
    expect(cards()).toEqual(['b.png', 'a.png']);

    fireEvent.dragStart(screen.getByRole('listitem', { name: 'b.png' }), { dataTransfer: dragged });
    fireEvent.drop(screen.getByRole('listitem', { name: 'a.png' }), { dataTransfer: dragged });
    expect(cards()).toEqual(['a.png', 'b.png']);

    fireEvent.dragOver(screen.getByRole('listitem', { name: 'a.png' }), { dataTransfer: transfer() });
    fireEvent.dragStart(screen.getByRole('listitem', { name: 'b.png' }), { dataTransfer: dragged });
    fireEvent.dragEnd(screen.getByRole('listitem', { name: 'b.png' }), { dataTransfer: dragged });
    expect(cards()).toEqual(['a.png', 'b.png']);
  });

  it('holds one entry when the maximum is one, and replaces it', async () => {
    const client = fakeClient(rootListing([first, second]));
    render(
      <CabinetProvider client={client}>
        <Field initial={[]} max={1} />
      </CabinetProvider>,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Choose files' }));
    fireEvent.click(await screen.findByRole('option', { name: /a\.png/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Pick' }));
    expect(await screen.findByRole('listitem', { name: 'a.png' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Replace file' })).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Replace file' }));
    fireEvent.doubleClick(await screen.findByRole('option', { name: /b\.png/ }));
    await waitFor(() => expect(screen.getByRole('listitem', { name: 'b.png' })).toBeTruthy());
    expect(screen.queryByRole('listitem', { name: 'a.png' })).toBeNull();
  });

  it('stops a full field, counts down the picker, and shows the footer slot', async () => {
    const client = fakeClient(rootListing([first, second, third]));
    render(
      <CabinetProvider client={client}>
        <Field initial={[first, second]} max={2} slots={{ inputFooter: ({ value, disabled }) => <p>Holds {value.length} · {String(disabled)}</p> }} />
      </CabinetProvider>,
    );

    expect(screen.getByRole('button', { name: 'Choose files' })).toHaveProperty('disabled', true);
    expect(screen.getByText('Holds 2 · false')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: /Remove a\.png/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Choose files' }));
    fireEvent.click(await screen.findByRole('option', { name: /c\.png/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Pick' }));
    expect(await screen.findByRole('listitem', { name: 'c.png' })).toBeTruthy();
  });

  it('works without a label, and draws the kind icon for an entry without a picture', () => {
    const client = fakeClient(() => listing());
    const plain = entry({ id: 'plain', name: 'plain.bin', kind: 'other', variants: {}, preview: { type: 'none' } });
    const { container } = render(
      <CabinetProvider client={client}>
        <Field initial={[plain]} label={undefined} />
      </CabinetProvider>,
    );

    expect(screen.getByRole('group').getAttribute('aria-labelledby')).toBeNull();
    expect(container.querySelector('.cab-card-thumb img')).toBeNull();
    expect(container.querySelector('.cab-card-thumb svg')).toBeTruthy();
  });

  it('disables itself when the form says so', () => {
    const client = fakeClient(() => listing());
    render(
      <CabinetProvider client={client}>
        <Field initial={[first]} disabled />
      </CabinetProvider>,
    );

    expect(screen.getByRole('button', { name: 'Choose files' })).toHaveProperty('disabled', true);
    expect(screen.getByRole('button', { name: 'Remove a.png' })).toHaveProperty('disabled', true);
    expect(screen.getByRole('listitem', { name: 'a.png' }).getAttribute('draggable')).toBe('false');
  });
});

describe('FilePicker', () => {
  it('picks entries, counts them against the limit, and reports them', async () => {
    const client = fakeClient(rootListing([first, second]));
    const onPick = vi.fn();
    render(
      <CabinetProvider client={client}>
        <FilePicker open onClose={() => {}} onPick={onPick} max={2} />
      </CabinetProvider>,
    );

    expect(screen.getByRole('dialog', { name: 'Choose files' })).toBeTruthy();
    fireEvent.click(await screen.findByRole('option', { name: /a\.png/ }));
    fireEvent.click(screen.getByRole('option', { name: /b\.png/ }), { ctrlKey: true });
    expect(screen.getByText('2 selected · up to 2')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Pick' }));

    await waitFor(() => expect(onPick).toHaveBeenCalledWith([expect.objectContaining({ id: 'a' }), expect.objectContaining({ id: 'b' })]));
  });

  it('takes one entry when the maximum is one, and lets a double-click pick it', async () => {
    const client = fakeClient(rootListing([first]));
    const onPick = vi.fn();
    const onClose = vi.fn();
    render(
      <CabinetProvider client={client}>
        <FilePicker open onClose={onClose} onPick={onPick} max={1} />
      </CabinetProvider>,
    );

    expect(screen.getByRole('dialog', { name: 'Choose a file' })).toBeTruthy();
    fireEvent.doubleClick(await screen.findByRole('option', { name: /a\.png/ }));
    await waitFor(() => expect(onPick).toHaveBeenCalledWith([expect.objectContaining({ id: 'a' })]));
    expect(onClose).toHaveBeenCalled();
  });

  it('leaves an entry alone that the folder does not accept', async () => {
    const client = fakeClient(rootListing([first]));
    const onPick = vi.fn();
    render(
      <CabinetProvider client={client}>
        <FilePicker open onClose={() => {}} onPick={onPick} accept={['pdf']} />
      </CabinetProvider>,
    );

    fireEvent.doubleClick(await screen.findByRole('option', { name: /a\.png/ }));
    expect(onPick).not.toHaveBeenCalled();
    expect(screen.getByRole('button', { name: 'Pick' })).toHaveProperty('disabled', true);
  });

  it('turns the picked remote files into entries and reports them', async () => {
    const client = fakeClient(() => mountListing());
    const onPick = vi.fn();
    const added = vi.fn();
    render(
      <CabinetProvider client={client} on={{ added }}>
        <FilePicker open onClose={() => {}} onPick={onPick} root="connections/marketing" accept={['image']} />
      </CabinetProvider>,
    );

    fireEvent.click(await screen.findByRole('option', { name: /front\.jpg/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Pick' }));

    await waitFor(() => expect(onPick).toHaveBeenCalledWith([expect.objectContaining({ id: 'entry-DRIVEITEM1' })]));
    expect(added).toHaveBeenCalledWith([expect.objectContaining({ id: 'entry-DRIVEITEM1' })]);
  });

  it('keeps the dialog open and reports a refused remote file', async () => {
    const client = fakeClient(() => mountListing());
    vi.mocked(client.addRemote).mockRejectedValue(new CabinetError(422, 'this folder accepts image, not pdf'));
    const onPick = vi.fn();
    const failed = vi.fn();
    render(
      <CabinetProvider client={client} on={{ error: failed }}>
        <FilePicker open onClose={() => {}} onPick={onPick} root="connections/marketing" />
      </CabinetProvider>,
    );

    fireEvent.doubleClick(await screen.findByRole('option', { name: /front\.jpg/ }));

    expect(await screen.findByText('this folder accepts image, not pdf')).toBeTruthy();
    expect(onPick).not.toHaveBeenCalled();
    expect(failed).toHaveBeenCalledWith(expect.objectContaining({ message: 'this folder accepts image, not pdf' }));
    expect(screen.getByRole('dialog')).toBeTruthy();
  });

  it('renders the footer slot and takes a title', async () => {
    const client = fakeClient(rootListing([first]));
    const onClose = vi.fn();
    render(
      <CabinetProvider client={client}>
        <FilePicker
          open
          onClose={onClose}
          onPick={() => {}}
          title="Pick a logo"
          slots={{ pickerFooter: ({ entries, close }) => (
            <button type="button" onClick={close}>
              Close with {entries.length}
            </button>
          ) }}
        />
      </CabinetProvider>,
    );

    expect(screen.getByRole('dialog', { name: 'Pick a logo' })).toBeTruthy();
    fireEvent.click(await screen.findByRole('option', { name: /a\.png/ }));
    fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Close with 1' }));
    expect(onClose).toHaveBeenCalled();
  });
});
