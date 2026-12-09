import type {
  ActionResult,
  ConnectionData,
  ConnectionUpdate,
  EntryData,
  EntryDetails,
  EntryUpdate,
  Listing,
  NewConnection,
  Stored,
} from './types';

export interface ClientOptions {
  /** Where the HTTP API is mounted. Default: `/cabinet`. */
  prefix?: string;
  /** Used for every request but uploads, which use `XMLHttpRequest` to report progress. */
  fetch?: typeof fetch;
  /** Sent with every request. */
  headers?: Record<string, string>;
}

export interface UploadOptions {
  /** Called with the share of bytes sent, from 0 to 1. */
  onProgress?: (fraction: number) => void;
  signal?: AbortSignal;
}

export interface ListOptions {
  search?: string;
  /** The `cursor` of the previous page. */
  cursor?: string | null;
  signal?: AbortSignal;
}

export class CabinetError extends Error {
  readonly status: number;
  readonly errors: Record<string, string[]> | undefined;

  constructor(status: number, message: string, errors?: Record<string, string[]>) {
    super(message);
    this.name = 'CabinetError';
    this.status = status;
    this.errors = errors;
  }
}

export interface CabinetClient {
  list(path: string, options?: ListOptions): Promise<Listing>;
  createFolder(parent: string, name: string): Promise<{ path: string }>;
  renameFolder(path: string, name: string): Promise<{ path: string }>;
  /** Moves a folder into `parent`; `''` is the root. */
  moveFolder(path: string, parent: string): Promise<{ path: string }>;
  deleteFolder(path: string): Promise<void>;
  upload(folder: string, file: File, options?: UploadOptions): Promise<Stored>;
  addLink(folder: string, url: string, name?: string): Promise<Stored>;
  /** Makes an entry for a remote file, or returns the entry that exists. */
  addRemote(connection: string, item: string, folder?: string): Promise<Stored>;
  entry(id: string): Promise<EntryDetails>;
  updateEntry(id: string, update: EntryUpdate): Promise<EntryData>;
  /** Makes a copy of the entry and its bytes, in `folder` or in the entry's folder. */
  duplicateEntry(id: string, folder?: string): Promise<EntryData>;
  deleteEntry(id: string): Promise<void>;
  runAction(action: string, entries: string[], input?: Record<string, unknown>): Promise<ActionResult>;
  connections(): Promise<ConnectionData[]>;
  createConnection(connection: NewConnection): Promise<ConnectionData>;
  updateConnection(id: string, update: ConnectionUpdate): Promise<ConnectionData>;
  /** Without `deleteEntries`, the entries of the connection become local entries. */
  deleteConnection(id: string, options?: { deleteEntries?: boolean }): Promise<void>;
  syncConnection(id: string): Promise<void>;
  /** The URL that starts the OAuth flow of a connector. Open it in the window. */
  connectUrl(connector: string, name: string, mount: string): string;
  thumbnailUrl(connection: string, item: string, size?: number): string;
}

type Method = 'GET' | 'POST' | 'PATCH' | 'DELETE';

export function createClient(options: ClientOptions = {}): CabinetClient {
  const prefix = (options.prefix ?? '/cabinet').replace(/\/+$/, '');
  const send = options.fetch ?? ((input, init) => globalThis.fetch(input, init));

  function headers(method: Method, json: boolean): Record<string, string> {
    return {
      Accept: 'application/json',
      ...(json ? { 'Content-Type': 'application/json' } : {}),
      ...(method === 'GET' ? {} : csrfHeader()),
      ...options.headers,
    };
  }

  async function request<T>(method: Method, path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
    const response = await send(prefix + path, {
      method,
      headers: headers(method, body !== undefined),
      body: body === undefined ? undefined : JSON.stringify(body),
      credentials: 'same-origin',
      signal,
    });
    const text = await response.text();
    if (!response.ok) {
      throw errorFrom(response.status, response.statusText, text);
    }
    return (text ? JSON.parse(text) : undefined) as T;
  }

  function upload(folder: string, file: File, { onProgress, signal }: UploadOptions = {}): Promise<Stored> {
    return new Promise((resolve, reject) => {
      const xhr = new XMLHttpRequest();
      xhr.open('POST', `${prefix}/entries`);
      xhr.withCredentials = true;
      for (const [name, value] of Object.entries(headers('POST', false))) {
        xhr.setRequestHeader(name, value);
      }
      xhr.upload.onprogress = (event) => {
        if (event.lengthComputable) onProgress?.(event.loaded / event.total);
      };
      xhr.onload = () => {
        if (xhr.status >= 200 && xhr.status < 300) {
          resolve(JSON.parse(xhr.responseText) as Stored);
        } else {
          reject(errorFrom(xhr.status, xhr.statusText, xhr.responseText));
        }
      };
      xhr.onerror = () => reject(new CabinetError(0, 'The upload failed. Check the connection.'));
      xhr.onabort = () => reject(new DOMException('The upload was canceled.', 'AbortError'));
      signal?.addEventListener('abort', () => xhr.abort(), { once: true });

      const body = new FormData();
      body.append('folder', folder);
      body.append('file', file);
      xhr.send(body);
    });
  }

  const entryPath = (id: string) => `/entries/${encodeURIComponent(id)}`;
  const connectionPath = (id: string) => `/connections/${encodeURIComponent(id)}`;

  return {
    list: (path, { search, cursor, signal } = {}) =>
      request('GET', `/folders?${query({ path, search, cursor: cursor ?? undefined })}`, undefined, signal),
    createFolder: (parent, name) => request('POST', '/folders', { parent, name }),
    renameFolder: (path, name) => request('PATCH', '/folders', { path, name }),
    moveFolder: (path, parent) => request('PATCH', '/folders', { path, parent }),
    // The spec sends the path in the body. The query keeps servers of version 1 working.
    deleteFolder: (path) => request('DELETE', `/folders?${query({ path })}`, { path }),
    upload,
    addLink: (folder, url, name) => request('POST', '/links', { folder, url, name }),
    addRemote: (connection, item, folder) => request('POST', '/remote-entries', { connection, item, folder }),
    entry: (id) => request('GET', entryPath(id)),
    updateEntry: (id, update) => request('PATCH', entryPath(id), update),
    duplicateEntry: (id, folder) => request('POST', `${entryPath(id)}/duplicates`, folder === undefined ? {} : { folder }),
    deleteEntry: (id) => request('DELETE', entryPath(id)),
    runAction: (action, entries, input) =>
      request('POST', `/actions/${encodeURIComponent(action)}`, input === undefined ? { entries } : { entries, input }),
    connections: () => request('GET', '/connections'),
    createConnection: (connection) => request('POST', '/connections', connection),
    updateConnection: (id, update) => request('PATCH', connectionPath(id), update),
    deleteConnection: (id, { deleteEntries = false } = {}) => request('DELETE', connectionPath(id), { delete_entries: deleteEntries }),
    syncConnection: (id) => request('POST', `${connectionPath(id)}/sync`),
    connectUrl: (connector, name, mount) => `${prefix}/connections/connect/${encodeURIComponent(connector)}?${query({ name, mount })}`,
    thumbnailUrl: (connection, item, size) =>
      `${prefix}${connectionPath(connection)}/thumbnails/${encodeURIComponent(item)}${size === undefined ? '' : `?size=${size}`}`,
  };
}

function query(params: Record<string, string | undefined>): string {
  const search = new URLSearchParams();
  for (const [name, value] of Object.entries(params)) {
    if (value) search.set(name, value);
  }
  return search.toString();
}

function csrfHeader(): Record<string, string> {
  if (typeof document === 'undefined') return {};
  const cookie = document.cookie.split('; ').find((part) => part.startsWith('XSRF-TOKEN='));
  return cookie ? { 'X-XSRF-TOKEN': decodeURIComponent(cookie.slice('XSRF-TOKEN='.length)) } : {};
}

function errorFrom(status: number, statusText: string, body: string): CabinetError {
  try {
    const json = JSON.parse(body) as { message?: unknown; errors?: Record<string, string[]> };
    if (typeof json.message === 'string') {
      return new CabinetError(status, json.message, json.errors);
    }
  } catch {
    // Not JSON, such as a proxy's error page.
  }
  return new CabinetError(status, statusText || `The request failed with status ${status}.`);
}
