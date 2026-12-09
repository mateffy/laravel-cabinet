import { afterEach, describe, expect, it, vi } from 'vitest';
import { CabinetError, createClient } from '../src/client';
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
});
