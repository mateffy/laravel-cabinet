import { afterEach, describe, expect, it, vi } from 'vitest';
import { type CabinetClient, CabinetError, createClient } from '../src/client';
import { listing } from './fixtures';

function respond(status: number, body?: unknown) {
  return vi.fn(async (_input: RequestInfo | URL, _init?: RequestInit) => new Response(body === undefined ? null : JSON.stringify(body), { status }));
}

afterEach(() => {
  document.cookie = 'XSRF-TOKEN=; expires=Thu, 01 Jan 1970 00:00:00 GMT';
  vi.unstubAllGlobals();
});

describe('createClient', () => {
  it('lists a folder with its path and search', async () => {
    const fetch = respond(200, listing());
    const client = createClient({ fetch, prefix: '/files/' });

    const result = await client.list('crm/contacts/42', { search: 'logo' });

    expect(result.folder.label).toBe('Acme Corp');
    const [url, init] = fetch.mock.calls[0]!;
    expect(url).toBe('/files/folders?path=crm%2Fcontacts%2F42&search=logo');
    expect(init?.method).toBe('GET');
    expect(init?.credentials).toBe('same-origin');
    expect(init?.headers).toMatchObject({ Accept: 'application/json' });
    expect(init?.headers).not.toHaveProperty('X-XSRF-TOKEN');
  });

  it('sends the decoded XSRF token and a JSON body on writes', async () => {
    document.cookie = `XSRF-TOKEN=${encodeURIComponent('abc=+/')}`;
    const fetch = respond(201, { path: 'drafts' });
    const client = createClient({ fetch, headers: { 'X-Tenant': 'acme' } });

    await expect(client.createFolder('', 'drafts')).resolves.toEqual({ path: 'drafts' });

    const [url, init] = fetch.mock.calls[0]!;
    expect(url).toBe('/cabinet/folders');
    expect(init?.method).toBe('POST');
    expect(init?.body).toBe(JSON.stringify({ parent: '', name: 'drafts' }));
    expect(init?.headers).toMatchObject({ 'X-XSRF-TOKEN': 'abc=+/', 'Content-Type': 'application/json', 'X-Tenant': 'acme' });
  });

  it('resolves deletes without a body', async () => {
    const fetch = respond(204);
    const client = createClient({ fetch });

    await expect(client.deleteEntry('01JACME')).resolves.toBeUndefined();
    expect(fetch.mock.calls[0]![0]).toBe('/cabinet/entries/01JACME');
    expect(fetch.mock.calls[0]![1]?.method).toBe('DELETE');
  });

  it('throws the server message as a CabinetError', async () => {
    const client = createClient({ fetch: respond(422, { message: 'this folder accepts image, not pdf', errors: { file: ['bad'] } }) });

    const error = await client.addLink('logos', 'https://globex.example/brochure.pdf').catch((error: unknown) => error);

    expect(error).toBeInstanceOf(CabinetError);
    expect(error).toMatchObject({ status: 422, message: 'this folder accepts image, not pdf', errors: { file: ['bad'] } });
  });

  it('falls back to the status text when the error is not JSON', async () => {
    const fetch = vi.fn(async () => new Response('<h1>Bad gateway</h1>', { status: 502, statusText: 'Bad Gateway' }));
    const error = await createClient({ fetch }).entry('x').catch((error: unknown) => error);
    expect(error).toMatchObject({ status: 502, message: 'Bad Gateway' });
  });

  it('uploads with progress over XMLHttpRequest', async () => {
    const sent: { url?: string; headers: Record<string, string>; body?: FormData } = { headers: {} };
    class FakeXhr {
      status = 0;
      statusText = '';
      responseText = '';
      withCredentials = false;
      upload: { onprogress?: (event: { lengthComputable: boolean; loaded: number; total: number }) => void } = {};
      onload?: () => void;
      open(_method: string, url: string) {
        sent.url = url;
      }
      setRequestHeader(name: string, value: string) {
        sent.headers[name] = value;
      }
      send(body: FormData) {
        sent.body = body;
        this.upload.onprogress?.({ lengthComputable: true, loaded: 50, total: 100 });
        this.status = 201;
        this.responseText = JSON.stringify({ entry: { id: 'new' }, replaced: ['old'] });
        this.onload?.();
      }
      abort() {}
    }
    vi.stubGlobal('XMLHttpRequest', FakeXhr);
    const progress: number[] = [];

    const stored = await createClient().upload('logos', new File(['png'], 'logo.png'), { onProgress: (value) => progress.push(value) });

    expect(stored).toEqual({ entry: { id: 'new' }, replaced: ['old'] });
    expect(progress).toEqual([0.5]);
    expect(sent.url).toBe('/cabinet/entries');
    expect(sent.headers.Accept).toBe('application/json');
    expect(sent.body?.get('folder')).toBe('logos');
    expect((sent.body?.get('file') as File).name).toBe('logo.png');
  });

  it('lists the next page with the cursor', async () => {
    const fetch = respond(200, listing());
    await createClient({ fetch }).list('connections/marketing', { cursor: 'page 2' });
    expect(fetch.mock.calls[0]![0]).toBe('/cabinet/folders?path=connections%2Fmarketing&cursor=page+2');
  });

  it('sends the folder path in the body of a folder delete', async () => {
    const fetch = respond(204);
    await createClient({ fetch }).deleteFolder('drafts');
    expect(fetch.mock.calls[0]![0]).toBe('/cabinet/folders?path=drafts');
    expect(fetch.mock.calls[0]![1]?.body).toBe(JSON.stringify({ path: 'drafts' }));
  });

  it.each([
    ['renameFolder', (client: CabinetClient) => client.renameFolder('crm/contacts/42/logos', 'brand'), 'PATCH', '/cabinet/folders', { path: 'crm/contacts/42/logos', name: 'brand' }],
    ['moveFolder', (client: CabinetClient) => client.moveFolder('drafts', 'crm/contacts/42'), 'PATCH', '/cabinet/folders', { path: 'drafts', parent: 'crm/contacts/42' }],
    ['updateEntry', (client: CabinetClient) => client.updateEntry('01JACME', { folder: 'shared' }), 'PATCH', '/cabinet/entries/01JACME', { folder: 'shared' }],
    ['duplicateEntry', (client: CabinetClient) => client.duplicateEntry('01JACME', 'shared'), 'POST', '/cabinet/entries/01JACME/duplicates', { folder: 'shared' }],
    ['duplicateEntry without a folder', (client: CabinetClient) => client.duplicateEntry('01JACME'), 'POST', '/cabinet/entries/01JACME/duplicates', {}],
    [
      'addRemote',
      (client: CabinetClient) => client.addRemote('01JCONN', 'DRIVEITEM1', 'connections/marketing'),
      'POST',
      '/cabinet/remote-entries',
      { connection: '01JCONN', item: 'DRIVEITEM1', folder: 'connections/marketing' },
    ],
    [
      'runAction',
      (client: CabinetClient) => client.runAction('send-to-client', ['a', 'b'], { channel: 'mail' }),
      'POST',
      '/cabinet/actions/send-to-client',
      { entries: ['a', 'b'], input: { channel: 'mail' } },
    ],
    ['runAction without input', (client: CabinetClient) => client.runAction('refresh', ['a']), 'POST', '/cabinet/actions/refresh', { entries: ['a'] }],
    ['connections', (client: CabinetClient) => client.connections(), 'GET', '/cabinet/connections', undefined],
    [
      'createConnection',
      (client: CabinetClient) =>
        client.createConnection({ connector: 'webdav', name: 'Globex', mount: 'connections/globex', config: { url: 'https://dav.globex.example' }, credentials: { password: 'secret' } }),
      'POST',
      '/cabinet/connections',
      { connector: 'webdav', name: 'Globex', mount: 'connections/globex', config: { url: 'https://dav.globex.example' }, credentials: { password: 'secret' } },
    ],
    ['updateConnection', (client: CabinetClient) => client.updateConnection('01JCONN', { name: 'Brand' }), 'PATCH', '/cabinet/connections/01JCONN', { name: 'Brand' }],
    ['deleteConnection', (client: CabinetClient) => client.deleteConnection('01JCONN', { deleteEntries: true }), 'DELETE', '/cabinet/connections/01JCONN', { delete_entries: true }],
    ['deleteConnection that keeps entries', (client: CabinetClient) => client.deleteConnection('01JCONN'), 'DELETE', '/cabinet/connections/01JCONN', { delete_entries: false }],
    ['syncConnection', (client: CabinetClient) => client.syncConnection('01JCONN'), 'POST', '/cabinet/connections/01JCONN/sync', undefined],
  ] as const)('sends %s to the spec route', async (_name, call, method, url, body) => {
    const fetch = respond(200, {});
    await call(createClient({ fetch }));
    const [sentUrl, init] = fetch.mock.calls[0]!;
    expect(sentUrl).toBe(url);
    expect(init?.method).toBe(method);
    expect(init?.body).toBe(body === undefined ? undefined : JSON.stringify(body));
  });

  it('resolves an accepted sync without a body', async () => {
    await expect(createClient({ fetch: respond(202) }).syncConnection('01JCONN')).resolves.toBeUndefined();
  });

  it('builds the connect and thumbnail URLs', () => {
    const client = createClient({ prefix: '/files' });
    expect(client.connectUrl('dropbox', 'Acme Dropbox', 'connections/acme')).toBe('/files/connections/connect/dropbox?name=Acme+Dropbox&mount=connections%2Facme');
    expect(client.thumbnailUrl('01JCONN', 'id:a/b', 320)).toBe('/files/connections/01JCONN/thumbnails/id%3Aa%2Fb?size=320');
    expect(client.thumbnailUrl('01JCONN', 'id:a/b')).toBe('/files/connections/01JCONN/thumbnails/id%3Aa%2Fb');
  });

  it('uses the global fetch without an option', async () => {
    const fetch = respond(200, listing());
    vi.stubGlobal('fetch', fetch);

    await createClient().list('crm/contacts/42');

    expect(fetch).toHaveBeenCalledOnce();
    expect(fetch.mock.calls[0]![0]).toBe('/cabinet/folders?path=crm%2Fcontacts%2F42');
  });

  it('sends no XSRF header when there is no document', async () => {
    const fetch = respond(201, { path: 'drafts' });
    vi.stubGlobal('document', undefined);
    try {
      await createClient({ fetch }).createFolder('', 'drafts');
      expect(fetch.mock.calls[0]![1]?.headers).not.toHaveProperty('X-XSRF-TOKEN');
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it('reports the status when the error body has no message', async () => {
    const client = createClient({ fetch: vi.fn(async () => new Response('{"error":"gone"}', { status: 500 })) });

    const error = await client.entry('x').catch((error: unknown) => error);

    expect(error).toMatchObject({ status: 500, message: 'The request failed with status 500.' });
  });

  it('rejects an upload that the server refuses', async () => {
    class FakeXhr {
      status = 422;
      statusText = 'Unprocessable Content';
      responseText = JSON.stringify({ message: 'this folder accepts image, not pdf' });
      withCredentials = false;
      upload: { onprogress?: () => void } = {};
      onload?: () => void;
      open() {}
      setRequestHeader() {}
      send() {
        this.onload?.();
      }
      abort() {}
    }
    vi.stubGlobal('XMLHttpRequest', FakeXhr);

    const error = await createClient().upload('logos', new File(['pdf'], 'x.pdf')).catch((error: unknown) => error);

    expect(error).toBeInstanceOf(CabinetError);
    expect(error).toMatchObject({ status: 422, message: 'this folder accepts image, not pdf' });
  });

  it('reports a failed and a canceled upload', async () => {
    class FailedXhr {
      status = 0;
      statusText = '';
      responseText = '';
      withCredentials = false;
      upload: { onprogress?: (event: { lengthComputable: boolean; loaded: number; total: number }) => void } = {};
      onload?: () => void;
      onerror?: () => void;
      onabort?: () => void;
      open() {}
      setRequestHeader() {}
      send() {
        this.upload.onprogress?.({ lengthComputable: false, loaded: 1, total: 2 });
        this.onerror?.();
      }
      abort() {}
    }
    class CanceledXhr extends FailedXhr {
      send() {
        this.upload.onprogress?.({ lengthComputable: false, loaded: 1, total: 2 });
      }
      abort() {
        this.onabort?.();
      }
    }
    vi.stubGlobal('XMLHttpRequest', FailedXhr);
    const failed = await createClient().upload('logos', new File(['x'], 'x.png')).catch((error: unknown) => error);
    expect(failed).toMatchObject({ status: 0, message: 'The upload failed. Check the connection.' });

    vi.stubGlobal('XMLHttpRequest', CanceledXhr);
    const controller = new AbortController();
    const pending = createClient().upload('logos', new File(['x'], 'x.png'), { signal: controller.signal });
    controller.abort();
    const canceled = await pending.catch((error: unknown) => error);
    expect(canceled).toBeInstanceOf(DOMException);
    expect((canceled as DOMException).name).toBe('AbortError');
  });
});
