import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it } from 'vitest';
import { CabinetProvider } from '../src/context';
import { FileBrowser } from '../src/FileBrowser';
import { FileInput } from '../src/FileInput';
import { FilePreview } from '../src/FilePreview';
import type { EntryData } from '../src/types';
import { entry, fakeClient, listing } from './fixtures';

afterEach(cleanup);

describe('FileBrowser', () => {
  it('shows the folder, its rules, and opens folders on double-click', async () => {
    const client = fakeClient((path) =>
      path === 'crm/contacts/42/drafts'
        ? listing({
            folder: { path, name: 'drafts', label: 'drafts', kind: 'dynamic', editable: true },
            breadcrumbs: [...listing().breadcrumbs, { path, label: 'drafts' }],
            folders: [],
            entries: [],
            rules: { accepts: [], sources: [], max_bytes: null, single: false, variants: [] },
          })
        : listing(),
    );
    render(
      <CabinetProvider client={client}>
        <FileBrowser root="crm/contacts/42" />
      </CabinetProvider>,
    );

    expect(await screen.findByText('logo.png')).toBeTruthy();
    expect(screen.getByText('Logos')).toBeTruthy();
    expect(screen.getByText('Images only · up to 5 MB · one file')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'CRM' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Acme Corp' })).toBeTruthy();

    fireEvent.doubleClick(screen.getByRole('option', { name: /drafts/ }));

    expect(await screen.findByText('This folder is empty.')).toBeTruthy();
    expect(client.list).toHaveBeenLastCalledWith('crm/contacts/42/drafts', expect.objectContaining({ search: '' }));
  });

  it('selects entries and reports them', async () => {
    const selections: EntryData[][] = [];
    render(
      <CabinetProvider client={fakeClient(() => listing())}>
        <FileBrowser root="crm/contacts/42" onSelectionChange={(entries) => selections.push(entries)} />
      </CabinetProvider>,
    );

    fireEvent.click(await screen.findByRole('option', { name: /logo\.png/ }));

    await waitFor(() => expect(selections.at(-1)?.map((selected) => selected.name)).toEqual(['logo.png']));
    expect(screen.getByRole('complementary', { name: 'Details' })).toBeTruthy();
  });
});

describe('FilePreview', () => {
  it('embeds only https players, sandboxed', () => {
    const youtube = entry({ kind: 'video', source: 'youtube', preview: { type: 'embed', url: 'https://www.youtube-nocookie.com/embed/abc', aspect: null } });
    const { container, rerender } = render(<FilePreview entry={youtube} />);

    const frame = container.querySelector('iframe');
    expect(frame?.getAttribute('sandbox')).toBe('allow-scripts allow-same-origin allow-presentation');
    expect(frame?.getAttribute('referrerpolicy')).toBe('strict-origin-when-cross-origin');

    rerender(<FilePreview entry={{ ...youtube, preview: { type: 'embed', url: 'http://globex.example/embed', aspect: 1 } }} />);
    expect(container.querySelector('iframe')).toBeNull();
  });

  it('uses a custom preview for the entry source', () => {
    const track = entry({ kind: 'audio', source: 'acme-music', preview: { type: 'link', url: 'acme-music:track:123' } });
    render(
      <CabinetProvider client={fakeClient(() => listing())} previews={{ 'acme-music': ({ entry }) => <p>Track {entry.name}</p> }}>
        <FilePreview entry={{ ...track, name: 'Theme' }} />
      </CabinetProvider>,
    );
    expect(screen.getByText('Track Theme')).toBeTruthy();
  });
});

describe('FileInput', () => {
  it('renders hidden inputs and removes entries', async () => {
    const first = entry({ id: 'a', name: 'acme.png' });
    const second = entry({ id: 'b', name: 'globex.png' });
    function Field() {
      const [value, setValue] = useState([first, second]);
      return <FileInput name="logos" label="Logos" value={value} onChange={setValue} />;
    }
    const { container } = render(
      <CabinetProvider client={fakeClient(() => listing())}>
        <Field />
      </CabinetProvider>,
    );

    const values = () => Array.from(container.querySelectorAll<HTMLInputElement>('input[name="logos[]"]'), (input) => input.value);
    expect(values()).toEqual(['a', 'b']);

    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Remove acme.png' })));
    expect(values()).toEqual(['b']);
  });
});
