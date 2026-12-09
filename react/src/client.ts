import type { EntryData, EntryDetails, EntryUpdate, Listing, Stored } from './types';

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
  entry(id: string): Promise<EntryDetails>;
  updateEntry(id: string, update: EntryUpdate): Promise<EntryData>;
  copyEntry(id: string, folder: string): Promise<EntryData>;
  deleteEntry(id: string): Promise<void>;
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

  return {
    list: (path, { search, signal } = {}) => request('GET', `/folders?${query({ path, search })}`, undefined, signal),
    createFolder: (parent, name) => request('POST', '/folders', { parent, name }),
    renameFolder: (path, name) => request('PATCH', '/folders', { path, name }),
    moveFolder: (path, parent) => request('PATCH', '/folders', { path, parent }),
    deleteFolder: (path) => request('DELETE', `/folders?${query({ path })}`),
    upload,
    addLink: (folder, url, name) => request('POST', '/links', { folder, url, name }),
    entry: (id) => request('GET', `/entries/${encodeURIComponent(id)}`),
    updateEntry: (id, update) => request('PATCH', `/entries/${encodeURIComponent(id)}`, update),
    copyEntry: (id, folder) => request('POST', `/entries/${encodeURIComponent(id)}/copies`, { folder }),
    deleteEntry: (id) => request('DELETE', `/entries/${encodeURIComponent(id)}`),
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
