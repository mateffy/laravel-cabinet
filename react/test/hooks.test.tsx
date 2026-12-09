import { act, cleanup, renderHook, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CabinetError } from '../src/client';
import { CabinetProvider } from '../src/context';
import { asCabinetError, isAbort, useFolder, useSelection, useUpload } from '../src/hooks';
import type { Listing, Stored } from '../src/types';
import { entry, fakeClient, listing } from './fixtures';

afterEach(cleanup);

function wrapperWith(client: ReturnType<typeof fakeClient>) {
  return ({ children }: { children: ReactNode }) => <CabinetProvider client={client}>{children}</CabinetProvider>;
}

describe('asCabinetError and isAbort', () => {
  it('keeps a CabinetError, wraps an Error, and names anything else', () => {
    const known = new CabinetError(422, 'no');
    expect(asCabinetError(known)).toBe(known);
    expect(asCabinetError(new Error('boom'))).toMatchObject({ status: 0, message: 'boom' });
    expect(asCabinetError('nope')).toMatchObject({ status: 0, message: 'Something went wrong.' });
    expect(isAbort(new DOMException('stop', 'AbortError'))).toBe(true);
    expect(isAbort(new DOMException('stop', 'TimeoutError'))).toBe(false);
    expect(isAbort(new Error('stop'))).toBe(false);
  });
});

describe('useFolder', () => {
  it('reports an error, then recovers after a refresh', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.list).mockRejectedValueOnce(new CabinetError(500, 'The folder is gone.'));
    const { result } = renderHook(() => useFolder('crm/contacts/42'), { wrapper: wrapperWith(client) });

    await waitFor(() => expect(result.current.error?.message).toBe('The folder is gone.'));
    expect(result.current.loading).toBe(false);
    expect(result.current.listing).toBeNull();

    act(() => result.current.refresh());
    await waitFor(() => expect(result.current.listing?.folder.label).toBe('Acme Corp'));
    expect(result.current.error).toBeNull();
  });

  it('fills the fields of a listing from a version 1 server', async () => {
    const old = listing() as Partial<Listing>;
    delete old.remote;
    delete old.actions;
    delete old.cursor;
    const client = fakeClient(() => old as Listing);
    const { result } = renderHook(() => useFolder('crm/contacts/42'), { wrapper: wrapperWith(client) });

    await waitFor(() => expect(result.current.listing?.folder.label).toBe('Acme Corp'));
    expect(result.current.listing).toMatchObject({ remote: [], actions: [], cursor: null });
  });

  it('ignores the failure of a request that was replaced', async () => {
    const old = listing() as Partial<Listing>;
    delete old.remote;
    delete old.actions;
    delete old.cursor;
    const client = fakeClient((path) => (path === 'old' ? (old as Listing) : listing()));
    let rejectOld: ((error: unknown) => void) | undefined;
    vi.mocked(client.list).mockImplementationOnce(() => new Promise<Listing>((_resolve, reject) => (rejectOld = reject)));

    const { result, rerender } = renderHook(({ path }) => useFolder(path), { wrapper: wrapperWith(client), initialProps: { path: 'old' } });

    rerender({ path: 'crm/contacts/42' });
    await waitFor(() => expect(result.current.listing?.folder.label).toBe('Acme Corp'));
    act(() => rejectOld?.(new Error('the first request lost the race')));

    await waitFor(() => expect(result.current.error).toBeNull());
    expect(result.current.listing?.remote).toEqual([]);
    expect(result.current.listing?.actions).toEqual([]);
  });

  it('adds the next page, ignores a page of another folder, and maps a failure', async () => {
    const client = fakeClient(() => listing({ cursor: 'page-1' }));
    const { result } = renderHook(() => useFolder('crm/contacts/42'), { wrapper: wrapperWith(client) });
    await waitFor(() => expect(result.current.listing?.cursor).toBe('page-1'));

    vi.mocked(client.list).mockResolvedValueOnce(listing({ entries: [entry({ id: 'second', name: 'second.png' })], cursor: 'page-2' }));
    act(() => result.current.loadMore());
    await waitFor(() => expect(result.current.listing?.entries.map((item) => item.name)).toEqual(['logo.png', 'second.png']));
    expect(result.current.loadingMore).toBe(false);

    vi.mocked(client.list).mockResolvedValueOnce(listing({ folder: { ...listing().folder, path: 'somewhere/else' }, entries: [], cursor: 'page-3' }));
    act(() => result.current.loadMore());
    await waitFor(() => expect(result.current.loadingMore).toBe(false));
    expect(result.current.listing?.entries).toHaveLength(2);
    expect(result.current.listing?.cursor).toBe('page-2');

    vi.mocked(client.list).mockRejectedValueOnce(new CabinetError(500, 'The page failed.'));
    act(() => result.current.loadMore());
    await waitFor(() => expect(result.current.error?.message).toBe('The page failed.'));
  });

  it('abandons a page that a refresh canceled', async () => {
    const client = fakeClient(() => listing({ cursor: 'page-1' }));
    const { result } = renderHook(() => useFolder('crm/contacts/42'), { wrapper: wrapperWith(client) });
    await waitFor(() => expect(result.current.listing?.cursor).toBe('page-1'));
    let rejectPage: ((error: unknown) => void) | undefined;
    vi.mocked(client.list).mockImplementationOnce(() => new Promise<Listing>((_resolve, reject) => (rejectPage = reject)));

    act(() => result.current.loadMore());
    expect(result.current.loadingMore).toBe(true);
    act(() => result.current.refresh());
    act(() => rejectPage?.(new Error('too late')));

    await waitFor(() => expect(result.current.loadingMore).toBe(false));
    expect(result.current.error).toBeNull();
  });
});

describe('useUpload', () => {
  const stored = (id: string): Stored => ({ entry: entry({ id, name: `${id}.png` }), replaced: [] });

  it('uploads a file and reports the progress and the result', async () => {
    const client = fakeClient(() => listing());
    let release: (() => void) | undefined;
    vi.mocked(client.upload).mockImplementation(async (_folder, _file, options) => {
      options?.onProgress?.(0.25);
      await new Promise<void>((resolve) => (release = resolve));
      return stored('new');
    });
    const settled = vi.fn();
    const { result } = renderHook(() => useUpload('logos', { onSettled: settled }), { wrapper: wrapperWith(client) });

    let pending: Promise<Stored[]> | undefined;
    await act(async () => {
      pending = result.current.upload([new File(['png'], 'logo.png')]);
    });
    expect(result.current.uploads[0]).toMatchObject({ name: 'logo.png', size: 3, folder: 'logos', status: 'uploading', progress: 0.25, error: null });

    await act(async () => {
      release?.();
      await pending;
    });
    expect(result.current.uploads[0]).toMatchObject({ status: 'done', progress: 1, error: null });
    expect(result.current.uploads[0]?.entry?.id).toBe('new');
    expect(settled).toHaveBeenCalledWith([stored('new')]);
    await expect(pending).resolves.toHaveLength(1);
  });

  it('reports a failed upload and a canceled one, and keeps uploading items when cleared', async () => {
    const client = fakeClient(() => listing());
    vi.mocked(client.upload)
      .mockRejectedValueOnce(new CabinetError(422, 'This folder accepts image, not pdf.'))
      .mockRejectedValueOnce(new DOMException('The upload was canceled.', 'AbortError'))
      .mockImplementationOnce(() => new Promise<Stored>(() => {}));
    const { result } = renderHook(() => useUpload('logos'), { wrapper: wrapperWith(client) });

    await act(async () => {
      await result.current.upload([new File(['pdf'], 'offer.pdf'), new File(['png'], 'logo.png')], 'shared');
    });
    expect(result.current.uploads.map((item) => item.status)).toEqual(['failed', 'canceled']);
    expect(result.current.uploads[0]?.error).toBe('This folder accepts image, not pdf.');
    expect(result.current.uploads[0]?.folder).toBe('shared');

    await act(async () => {
      void result.current.upload([new File(['x'], 'big.bin')]);
    });
    await waitFor(() => expect(result.current.uploads).toHaveLength(3));
    act(() => result.current.clear());
    expect(result.current.uploads).toHaveLength(1);
    expect(result.current.uploads[0]?.status).toBe('uploading');
    act(() => result.current.uploads[0]?.cancel());
    expect(client.upload).toHaveBeenCalledTimes(3);
  });
});

describe('useSelection', () => {
  it('does nothing when nothing may be selected', () => {
    const { result } = renderHook(() => useSelection('none'));
    act(() => result.current.select('a', ['a', 'b']));
    expect(result.current.keys).toEqual([]);
  });

  it('replaces the keys in single mode', () => {
    const { result } = renderHook(() => useSelection('single'));
    act(() => result.current.select('a', ['a', 'b']));
    act(() => result.current.select('b', ['a', 'b'], { toggle: true, range: true }));
    expect(result.current.keys).toEqual(['b']);
  });

  it('toggles and takes a range in multiple mode', () => {
    const { result } = renderHook(() => useSelection());
    act(() => result.current.select('b', ['a', 'b', 'c', 'd']));
    act(() => result.current.select('d', ['a', 'b', 'c', 'd'], { toggle: true }));
    expect(result.current.keys).toEqual(['b', 'd']);
    act(() => result.current.select('d', ['a', 'b', 'c', 'd'], { toggle: true }));
    expect(result.current.keys).toEqual(['b']);

    act(() => result.current.clear());
    act(() => result.current.select('b', ['a', 'b', 'c', 'd']));
    act(() => result.current.select('d', ['a', 'b', 'c', 'd'], { range: true }));
    expect(result.current.keys).toEqual(['b', 'c', 'd']);

    act(() => result.current.select('a', ['a', 'b', 'c', 'd'], { range: true, toggle: true }));
    expect(result.current.keys).toEqual(['b', 'c', 'd', 'a']);
    expect(result.current.isSelected('a')).toBe(true);
    expect(result.current.isSelected('z')).toBe(false);
  });

  it('starts a new range when the anchor left the list', () => {
    const { result } = renderHook(() => useSelection());
    act(() => result.current.select('a', ['a', 'b', 'c']));
    act(() => result.current.select('c', ['b', 'c'], { range: true }));
    expect(result.current.keys).toEqual(['c']);
  });

  it('sets keys directly', () => {
    const { result } = renderHook(() => useSelection());
    act(() => result.current.set(['x', 'y']));
    expect(result.current.keys).toEqual(['x', 'y']);
  });
});
