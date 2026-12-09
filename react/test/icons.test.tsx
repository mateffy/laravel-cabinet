import { cleanup, render } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { CabinetProvider } from '../src/context';
import { DefaultIcon, Icon, iconNames, KindIcon } from '../src/icons';
import type { Kind } from '../src/types';
import { fakeClient, listing } from './fixtures';

afterEach(cleanup);

const kinds: Kind[] = ['image', 'video', 'audio', 'pdf', 'document', 'spreadsheet', 'presentation', 'archive', 'text', 'link', 'record', 'other'];

describe('icons', () => {
  it('draws every built-in icon', () => {
    for (const name of iconNames) {
      const { container, unmount } = render(<DefaultIcon name={name} className="cab-test-icon" />);
      const svg = container.querySelector('svg');
      expect(svg, `the icon ${name}`).toBeTruthy();
      expect(svg?.getAttribute('class')).toBe('cab-test-icon');
      unmount();
    }
  });

  it('draws an icon for every kind', () => {
    for (const kind of kinds) {
      const { container, unmount } = render(<KindIcon kind={kind} />);
      expect(container.querySelector('svg'), `the kind ${kind}`).toBeTruthy();
      unmount();
    }
    const { container } = render(<KindIcon kind="other" width={32} />);
    expect(container.querySelector('svg')?.getAttribute('width')).toBe('32');
  });

  it('shows an image for a URL and the other-file icon for an unknown name', () => {
    const url = render(<DefaultIcon name="data:image/png;base64,AAAA" />);
    expect(url.container.querySelector('img')?.getAttribute('src')).toBe('data:image/png;base64,AAAA');
    url.unmount();
    const fallback = render(<DefaultIcon name="not-an-icon" />);
    expect(fallback.container.querySelector('svg')).toBeTruthy();
  });

  it('uses the custom Icon component when the app gives one', () => {
    const { container } = render(
      <CabinetProvider client={fakeClient(() => listing())} components={{ Icon: ({ name, className }) => <i data-name={name} className={className} /> }}>
        <Icon name="upload" />
      </CabinetProvider>,
    );
    expect(container.querySelector('i')?.getAttribute('data-name')).toBe('upload');
  });
});
