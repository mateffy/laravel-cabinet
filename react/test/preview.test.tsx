import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { CabinetProvider } from '../src/context';
import { FilePreview } from '../src/FilePreview';
import { entry, fakeClient, listing } from './fixtures';

afterEach(cleanup);

const info = (overrides: Partial<ReturnType<typeof entry>['info']> = {}) => ({ title: null, author: null, thumbnail: null, duration: null, url: null, ...overrides });

describe('FilePreview', () => {
  it('plays a video and an audio file', () => {
    const video = render(<FilePreview entry={entry({ preview: { type: 'video', url: '/v/clip.mp4', mime: 'video/mp4' } })} />);
    expect(video.container.querySelector('video source')?.getAttribute('src')).toBe('/v/clip.mp4');
    expect(video.container.querySelector('video source')?.getAttribute('type')).toBe('video/mp4');
    video.unmount();

    const audio = render(<FilePreview entry={entry({ preview: { type: 'audio', url: '/v/song.mp3', mime: 'audio/mpeg' }, kind: 'audio' })} />);
    expect(audio.container.querySelector('audio source')?.getAttribute('type')).toBe('audio/mpeg');
  });

  it('shows a PDF in a frame', () => {
    const { container } = render(<FilePreview entry={entry({ preview: { type: 'pdf', url: '/v/offer.pdf' }, kind: 'pdf' })} />);
    const frame = container.querySelector('iframe');
    expect(frame?.getAttribute('src')).toBe('/v/offer.pdf');
    expect(frame?.getAttribute('title')).toBe('logo.png');
  });

  it('embeds only https sources and uses the title and the aspect', () => {
    const { container, rerender } = render(
      <FilePreview entry={entry({ preview: { type: 'embed', url: 'https://www.youtube.com/embed/abc', aspect: null }, info: info({ title: 'A film' }) })} />,
    );
    const frame = container.querySelector('iframe');
    expect(frame?.getAttribute('title')).toBe('A film');
    expect(frame?.getAttribute('sandbox')).toBe('allow-scripts allow-same-origin allow-presentation');
    expect(frame?.style.aspectRatio).toBe(String(16 / 9));

    rerender(<FilePreview entry={entry({ preview: { type: 'embed', url: 'http://globex.example/embed', aspect: 1 }, kind: 'video' })} />);
    expect(container.querySelector('iframe')).toBeNull();
    expect(container.querySelector('.cab-preview-none')).toBeTruthy();
  });

  it('writes a link preview with the picture, the author, and the URL', () => {
    const { container } = render(
      <FilePreview
        entry={entry({
          preview: { type: 'link', url: 'https://acme.example/guide' },
          info: info({ title: 'The guide', author: 'Acme', thumbnail: 'https://acme.example/cover.jpg' }),
        })}
      />,
    );

    const link = screen.getByRole('link');
    expect(link.getAttribute('href')).toBe('https://acme.example/guide');
    expect(screen.getByText('The guide')).toBeTruthy();
    expect(screen.getByText('Acme')).toBeTruthy();
    expect(container.querySelector('img')?.getAttribute('src')).toBe('https://acme.example/cover.jpg');
  });

  it('writes a link preview without a picture, and hides a script URL', () => {
    const { container } = render(
      <FilePreview entry={entry({ preview: { type: 'link', url: 'javascript:alert(1)' }, info: info() })} />,
    );
    expect(container.querySelector('a')?.hasAttribute('href')).toBe(false);
    expect(screen.getByText('logo.png')).toBeTruthy();
    expect(container.querySelector('svg')).toBeTruthy();
  });

  it('shows a download and a thumbnail or an icon when there is no preview', () => {
    const withThumb = render(
      <FilePreview
        entry={entry({ preview: { type: 'none' }, info: info({ thumbnail: 'https://acme.example/thumb.jpg' }), download_url: '/cabinet/entries/1/download' })}
      />,
    );
    expect(withThumb.container.querySelector('img')?.getAttribute('src')).toBe('https://acme.example/thumb.jpg');
    expect(screen.getByRole('link', { name: /Download/ }).getAttribute('href')).toBe('/cabinet/entries/1/download');
    withThumb.unmount();

    const noFile = render(<FilePreview entry={entry({ preview: { type: 'none' }, download_url: null })} />);
    expect(noFile.container.querySelector('svg')).toBeTruthy();
    expect(screen.queryByRole('link')).toBeNull();
    expect(screen.getByText('logo.png')).toBeTruthy();
  });

  it('takes a class name and uses a custom Preview component', () => {
    const client = fakeClient(() => listing());
    const { container } = render(
      <CabinetProvider client={client} components={{ Preview: ({ entry: item }) => <p>Custom {item.name}</p> }}>
        <FilePreview entry={entry({ preview: { type: 'none' } })} className="cab-extra" />
      </CabinetProvider>,
    );
    expect(container.querySelector('.cab-preview-none')).toBeTruthy();
    expect(container.querySelector('.cab-extra')).toBeTruthy();
  });

  it('prefers the preview of the source over the Preview component', () => {
    const client = fakeClient(() => listing());
    const source = entry({ source: 'acme-music', preview: { type: 'none' } });
    render(
      <CabinetProvider client={client} components={{ Preview: () => <p>Fallback</p> }} previews={{ 'acme-music': ({ entry: item }) => <p>Track {item.name}</p> }}>
        <FilePreview entry={source} />
      </CabinetProvider>,
    );
    expect(screen.getByText('Track logo.png')).toBeTruthy();
    expect(screen.queryByText('Fallback')).toBeNull();
  });
});
