import { act, cleanup, render, renderHook, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import * as cabinet from '../src/index';
import { entry, listing } from './fixtures';

afterEach(cleanup);

function stubClient(body: unknown) {
  return cabinet.createClient({ fetch: vi.fn(async () => new Response(JSON.stringify(body), { status: 200 })) });
}

describe('the package entry point', () => {
  it('renders the file browser with the real client', async () => {
    const client = stubClient(listing());
    render(
      <cabinet.CabinetProvider client={client}>
        <cabinet.FileBrowser root="crm/contacts/42" />
      </cabinet.CabinetProvider>,
    );

    expect(await screen.findByText('logo.png')).toBeTruthy();
  });

  it('gives the helpers of the package', () => {
    expect(cabinet.humanSize(2048)).toBe('2 KB');
    expect(cabinet.ids([entry({ id: 'a' })])).toEqual(['a']);
    expect(cabinet.rulesHint({ accepts: ['image'], sources: [], max_bytes: 1024, single: true, variants: [] })).toBe('Images only · up to 1 KB · one file');
    expect(cabinet.thumbnailOf(entry(), 'thumb')).toBe('/cabinet/entries/01JACME0000000000000000001/variants/thumb');
    expect(cabinet.iconNames).toContain('folder');
    expect(cabinet.defaultLabels.upload).toBe('Upload');
    expect(cabinet.builtinConnectors.map((connector) => connector.name)).toContain('webdav');
    expect(cabinet.mountFor('connections', 'Marketing')).toBe('connections/marketing');
    expect(new cabinet.CabinetError(404, 'No such file.')).toMatchObject({ status: 404, message: 'No such file.' });
  });

  it('renders the icons, the preview, the form field, the picker, and the connections panel', async () => {
    const client = stubClient(listing());
    const { container } = render(
      <cabinet.CabinetProvider client={client}>
        <cabinet.Icon name="upload" />
        <cabinet.DefaultIcon name="trash" />
        <cabinet.FilePreview entry={entry()} />
        <cabinet.FileInput name="files" label="Files" value={[]} onChange={() => {}} />
        <cabinet.FilePicker open={false} onClose={() => {}} onPick={() => {}} />
        <cabinet.ConnectionsPanel />
      </cabinet.CabinetProvider>,
    );

    expect(container.querySelectorAll('svg').length).toBeGreaterThan(1);
    expect(container.querySelector('img')?.getAttribute('alt')).toBe('logo.png');
    expect(screen.getByRole('group', { name: 'Files' })).toBeTruthy();
  });

  it('gives the hooks of the package', async () => {
    const client = stubClient(listing());
    const wrapper = ({ children }: { children: React.ReactNode }) => <cabinet.CabinetProvider client={client}>{children}</cabinet.CabinetProvider>;

    const folder = renderHook(() => cabinet.useFolder('crm/contacts/42'), { wrapper });
    await act(async () => {});
    expect(folder.result.current.listing?.folder.label).toBe('Acme Corp');

    const selection = renderHook(() => cabinet.useSelection(), { wrapper });
    act(() => selection.result.current.select('a', ['a', 'b']));
    expect(selection.result.current.keys).toEqual(['a']);

    const uploads = renderHook(() => cabinet.useUpload('logos'), { wrapper });
    expect(uploads.result.current.uploads).toEqual([]);

    const connections = renderHook(() => cabinet.useConnections(), { wrapper });
    await act(async () => {});
    expect(Array.isArray(connections.result.current.connections)).toBe(false);
  });

  it('refuses to work without a provider', () => {
    function NeedsProvider() {
      cabinet.useCabinet();
      return null;
    }
    const logged = vi.spyOn(console, 'error').mockImplementation(() => {});
    try {
      expect(() => render(<NeedsProvider />)).toThrow('useCabinet() needs a <CabinetProvider> above it.');
    } finally {
      logged.mockRestore();
    }
  });
});
