import { useCallback, useEffect, useRef, useState } from 'react';
import { CabinetError } from './client';
import { useCabinet } from './context';
import { appendPage } from './browser/items';
import type { EntryData, Listing, Stored } from './types';

export function asCabinetError(error: unknown): CabinetError {
  if (error instanceof CabinetError) return error;
  return new CabinetError(0, error instanceof Error ? error.message : 'Something went wrong.');
}

export function isAbort(error: unknown): boolean {
  return error instanceof DOMException && error.name === 'AbortError';
}

export interface FolderState {
  listing: Listing | null;
  loading: boolean;
  error: CabinetError | null;
  refresh: () => void;
  /** Loads the next page when `listing.cursor` is set. The page is added to `listing`. */
  loadMore: () => void;
  loadingMore: boolean;
}

/** The listing of the folder at `path` (`''` is the root). It keeps the last listing while loading. */
export function useFolder(path: string, { search = '' }: { search?: string } = {}): FolderState {
  const { client } = useCabinet();
  const [listing, setListing] = useState<Listing | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadingMore, setLoadingMore] = useState(false);
  const [error, setError] = useState<CabinetError | null>(null);
  const [version, setVersion] = useState(0);
  const more = useRef<AbortController | null>(null);

  useEffect(() => {
    const controller = new AbortController();
    more.current?.abort();
    setLoading(true);
    setLoadingMore(false);
    client.list(path, { search, signal: controller.signal }).then(
      (listing) => {
        setListing(withDefaults(listing));
        setError(null);
        setLoading(false);
      },
      (error: unknown) => {
        if (controller.signal.aborted) return;
        setError(asCabinetError(error));
        setLoading(false);
      },
    );
    return () => controller.abort();
  }, [client, path, search, version]);

  const refresh = useCallback(() => setVersion((version) => version + 1), []);

  const loadMore = useCallback(() => {
    if (!listing?.cursor || more.current) return;
    const controller = new AbortController();
    more.current = controller;
    setLoadingMore(true);
    client
      .list(listing.folder.path, { search, cursor: listing.cursor, signal: controller.signal })
      .then(
        (page) => setListing((current) => (current?.folder.path === page.folder.path ? appendPage(current, withDefaults(page)) : current)),
        (error: unknown) => controller.signal.aborted || setError(asCabinetError(error)),
      )
      .finally(() => {
        if (more.current === controller) more.current = null;
        setLoadingMore(false);
      });
  }, [client, listing, search]);

  return { listing, loading, error, refresh, loadMore, loadingMore };
}

/** Fills the fields of version 2, so a server of version 1 still works. */
function withDefaults(listing: Listing): Listing {
  return { ...listing, remote: listing.remote ?? [], cursor: listing.cursor ?? null, actions: listing.actions ?? [] };
}

export interface UploadItem {
  id: number;
  name: string;
  size: number;
  folder: string;
  /** The share of bytes sent, from 0 to 1. */
  progress: number;
  status: 'uploading' | 'done' | 'failed' | 'canceled';
  error: string | null;
  entry: EntryData | null;
  cancel: () => void;
}

export interface UseUploadOptions {
  /** Called once a batch of files is through, whether or not each one succeeded. */
  onSettled?: (stored: Stored[]) => void;
}

export interface Uploads {
  /** Uploads files into the hook's folder, or into `folder`. Resolves with the ones that went through. */
  upload: (files: Iterable<File>, folder?: string) => Promise<Stored[]>;
  uploads: UploadItem[];
  /** Forgets the uploads that are finished. */
  clear: () => void;
}

export function useUpload(folder: string, { onSettled }: UseUploadOptions = {}): Uploads {
  const { client } = useCabinet();
  const [uploads, setUploads] = useState<UploadItem[]>([]);
  const nextId = useRef(0);
  const settled = useRef(onSettled);
  useEffect(() => {
    settled.current = onSettled;
  });

  const update = useCallback((id: number, change: Partial<UploadItem>) => {
    setUploads((uploads) => uploads.map((item) => (item.id === id ? { ...item, ...change } : item)));
  }, []);

  const uploadOne = useCallback(
    async (file: File, target: string): Promise<Stored | null> => {
      const id = nextId.current++;
      const controller = new AbortController();
      const item: UploadItem = {
        id,
        name: file.name,
        size: file.size,
        folder: target,
        progress: 0,
        status: 'uploading',
        error: null,
        entry: null,
        cancel: () => controller.abort(),
      };
      setUploads((uploads) => [...uploads, item]);
      try {
        const stored = await client.upload(target, file, {
          signal: controller.signal,
          onProgress: (progress) => update(id, { progress }),
        });
        update(id, { status: 'done', progress: 1, entry: stored.entry });
        return stored;
      } catch (error) {
        update(id, isAbort(error) ? { status: 'canceled' } : { status: 'failed', error: asCabinetError(error).message });
        return null;
      }
    },
    [client, update],
  );

  const upload = useCallback(
    async (files: Iterable<File>, target: string = folder) => {
      const results = await Promise.all(Array.from(files, (file) => uploadOne(file, target)));
      const stored = results.filter((result): result is Stored => result !== null);
      settled.current?.(stored);
      return stored;
    },
    [folder, uploadOne],
  );

  const clear = useCallback(() => setUploads((uploads) => uploads.filter((item) => item.status === 'uploading')), []);

  return { upload, uploads, clear };
}

export type SelectionMode = 'none' | 'single' | 'multiple';

export interface SelectModifiers {
  /** Cmd or Ctrl: add or remove one key. */
  toggle?: boolean;
  /** Shift: select from the last clicked key to this one. */
  range?: boolean;
}

export interface Selection {
  keys: string[];
  isSelected: (key: string) => boolean;
  /** Selects `key` like a click would; `order` is every selectable key in display order. */
  select: (key: string, order: readonly string[], modifiers?: SelectModifiers) => void;
  set: (keys: string[]) => void;
  clear: () => void;
}

export function useSelection(mode: SelectionMode = 'multiple'): Selection {
  const [keys, setKeys] = useState<string[]>([]);
  const anchor = useRef<string | null>(null);

  const select = useCallback(
    (key: string, order: readonly string[], { toggle = false, range = false }: SelectModifiers = {}) => {
      if (mode === 'none') return;
      const from = anchor.current === null ? -1 : order.indexOf(anchor.current);
      const to = order.indexOf(key);
      if (!range || mode === 'single' || from < 0) anchor.current = key;

      setKeys((current) => {
        if (mode === 'single') return [key];
        if (range && from >= 0 && to >= 0) {
          const span = order.slice(Math.min(from, to), Math.max(from, to) + 1);
          return toggle ? [...new Set([...current, ...span])] : span;
        }
        if (toggle) return current.includes(key) ? current.filter((item) => item !== key) : [...current, key];
        return [key];
      });
    },
    [mode],
  );

  const isSelected = useCallback((key: string) => keys.includes(key), [keys]);
  const clear = useCallback(() => {
    anchor.current = null;
    setKeys([]);
  }, []);

  return { keys, isSelected, select, set: setKeys, clear };
}
