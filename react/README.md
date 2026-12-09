# @laravel-cabinet/react

React components for laravel-cabinet. The package has a file browser, a file picker dialog, a form field, and a preview component. The components use the HTTP API of the `laravel-cabinet` crate.

## Requirements

- React 19 and React DOM 19.
- An app that uses the `laravel-cabinet` crate with its HTTP routes on (`CABINET_ROUTES=true`, the default).
- An authorizer in the app. Without an authorizer, the API refuses all requests with status 403.

The package has no runtime dependencies.

## Install

```sh
npm install @laravel-cabinet/react
```

## Set up

1. Make a client. The client sends requests to the API on the same origin, with the session cookie.
2. Put a `CabinetProvider` around the part of the app that shows files.
3. Import the stylesheet one time, for example in the app entry file.

```tsx
import { CabinetProvider, createClient } from '@laravel-cabinet/react';
import '@laravel-cabinet/react/styles.css';

const cabinet = createClient(); // The API is at /cabinet.

export function App({ children }: { children: React.ReactNode }) {
  return <CabinetProvider client={cabinet}>{children}</CabinetProvider>;
}
```

### Client options

| Option | Default | Description |
| --- | --- | --- |
| `prefix` | `'/cabinet'` | The path where the API is. Use the same value as `CABINET_PREFIX`. |
| `fetch` | `globalThis.fetch` | The function for all requests except uploads. Uploads use `XMLHttpRequest` to report progress. |
| `headers` | `{}` | Headers for each request. |

The client reads the `XSRF-TOKEN` cookie and sends its value in the `X-XSRF-TOKEN` header on each request that is not `GET`.

## File browser

`FileBrowser` shows one folder at a time. In this example, the user sees the folder of contact 42 and its subfolders. The user cannot go above that folder.

```tsx
import { FileBrowser } from '@laravel-cabinet/react';

export function ContactFiles({ contactId }: { contactId: number }) {
  return <FileBrowser root={`crm/contacts/${contactId}`} thumbnail="thumb" height={560} />;
}
```

The browser has these parts:

- Breadcrumbs, from `root` to the current folder.
- A toolbar with **New folder**, **Upload**, **Add link**, a search field, and a grid or list view.
- A line with the rules of the folder, for example "Images only · up to 5 MB · one file".
- Folders first, then entries. A fixed folder shows a lock icon.
- A details panel for one selected entry. The panel shows a preview, the file data, and the other folders that use the same file ("Used in").
- A tray with the progress of each upload.
- Error messages from the server, in messages that the user can close.

### Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `root` | `string` | `''` | The highest folder that the user can open. |
| `path` | `string` | — | The folder to show. Use it with `onPathChange` to control the browser. |
| `onPathChange` | `(path: string) => void` | — | Called when the user opens a folder. |
| `view` | `'grid' \| 'list'` | `'grid'` | The view at the start. The toolbar changes it. |
| `thumbnail` | `string` | first variant | The image variant for tiles. |
| `selectable` | `'none' \| 'single' \| 'multiple'` | `'multiple'` | How many items the user can select. |
| `accept` | `Kind[]` | all kinds | The kinds of entries that the user can select. Other entries are dimmed. |
| `onSelectionChange` | `(entries: EntryData[]) => void` | — | Called with the selected entries. Folders are not included. |
| `onOpen` | `(entry: EntryData) => void` | preview dialog | Called when the user opens an entry. |
| `height` | `number \| string` | — | The height of the browser. |
| `className` | `string` | — | A class for the root element. |

### Thumbnails

The browser uses the first image that it finds, in this sequence:

1. The variant that `thumbnail` names.
2. The first variant of the entry.
3. The image itself, for image entries.
4. The thumbnail from the source, for example of a YouTube video.

If there is no image, the browser shows an icon for the kind. Video entries show a play badge.

Variant names come from your app. To make TypeScript check them, give the type argument:

```tsx
type Variant = 'thumb' | 'card';

<FileBrowser<Variant> thumbnail="thumb" />;
```

### Mouse and keyboard

| Action | Result |
| --- | --- |
| Click | Selects the item. |
| Cmd+click or Ctrl+click | Adds the item to the selection, or removes it. |
| Shift+click | Selects all items from the last clicked item to this item. |
| Double-click or Enter | Opens the folder or the entry. |
| Space | Adds the item to the selection, or removes it. |
| Arrow keys | Moves the focus to the next or previous item. |
| Cmd+A or Ctrl+A | Selects all items. |
| Escape | Clears the selection. |
| F2 | Starts to rename the item. Enter saves the name. Escape cancels. |
| Delete or Backspace | Asks to delete the selected items. |
| Right-click or the menu key | Opens the menu: **Open**, **Rename**, **Download**, **Delete**. |
| Cmd+V or Ctrl+V | Adds a link from a URL in the clipboard, or uploads files from the clipboard. |
| Drop files on the browser | Uploads the files to the current folder. |
| Drop files on a folder | Uploads the files to that folder. |
| Drag items to a folder or a breadcrumb | Moves the items to that folder. |

The user can rename, move, and delete only folders that have `editable: true`. For entries, the server decides. If the server refuses an action, the browser shows the message from the server.

## File picker

`FilePicker` is a dialog with a file browser. The **Pick** button is disabled until the selection is valid. A double-click on an entry picks only that entry.

```tsx
import { FilePicker, type EntryData } from '@laravel-cabinet/react';
import { useState } from 'react';

export function ChooseLogo({ onChoose }: { onChoose: (logo: EntryData) => void }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Choose logo
      </button>
      <FilePicker
        open={open}
        onClose={() => setOpen(false)}
        onPick={([logo]) => logo && onChoose(logo)}
        root="crm/contacts/42"
        accept={['image']}
        max={1}
      />
    </>
  );
}
```

| Prop | Type | Description |
| --- | --- | --- |
| `open` | `boolean` | Shows the dialog. |
| `onClose` | `() => void` | Called on Escape, on **Cancel**, and after a pick. |
| `onPick` | `(entries: EntryData[]) => void` | Called with the picked entries. |
| `root` | `string` | The highest folder that the user can open. |
| `accept` | `Kind[]` | The kinds that the user can pick. |
| `max` | `number` | The maximum number of entries. With `1`, the user can select one entry only. |
| `title` | `string` | The title of the dialog. |
| `thumbnail` | `string` | The image variant for tiles. |

## Form field

`FileInput` shows the chosen entries as cards. Each card has a remove button. **Choose files** opens a `FilePicker`. To change the sequence, drag a card, or focus a card and push Alt and an arrow key.

If you set `name`, the field adds one hidden input `name[]` for each entry ID. A normal form post then sends the IDs.

### With the Inertia form helper

Keep the entries for the field, and put their IDs in the form data. The `ids` function gives the IDs of a list of entries.

```tsx
import { useForm } from '@inertiajs/react';
import { FileInput, ids, type EntryData } from '@laravel-cabinet/react';
import { useState } from 'react';

interface Props {
  contact: { id: number; name: string };
  logos: EntryData[];
}

export default function EditContact({ contact, logos }: Props) {
  const [files, setFiles] = useState(logos);
  const form = useForm({ name: contact.name, logo_ids: ids(logos) });

  function changeLogos(entries: EntryData[]) {
    setFiles(entries);
    form.setData('logo_ids', ids(entries));
  }

  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        form.put(`/contacts/${contact.id}`);
      }}
    >
      <FileInput
        label="Logos"
        value={files}
        onChange={changeLogos}
        root={`crm/contacts/${contact.id}`}
        accept={['image']}
        max={3}
      />
      {form.errors.logo_ids && <p>{form.errors.logo_ids}</p>}
      <button type="submit" disabled={form.processing}>
        Save
      </button>
    </form>
  );
}
```

The server receives `logo_ids` as a list of entry IDs, in the sequence that the user set.

| Prop | Type | Description |
| --- | --- | --- |
| `value` | `EntryData[]` | The chosen entries. |
| `onChange` | `(entries: EntryData[]) => void` | Called with the new list. |
| `root` | `string` | The highest folder that the picker can open. |
| `accept` | `Kind[]` | The kinds that the user can choose. |
| `max` | `number` | The maximum number of entries. With `1`, a new pick replaces the entry. |
| `name` | `string` | Adds hidden inputs `name[]` with the entry IDs. |
| `label` | `string` | The label of the field. |
| `thumbnail` | `string` | The image variant for cards and tiles. |
| `disabled` | `boolean` | Disables the field. |

## Previews

`FilePreview` shows one entry. The `preview` field of the entry selects the view:

| `preview.type` | View |
| --- | --- |
| `image` | An image. |
| `video` | A video player. |
| `audio` | An audio player. |
| `pdf` | The PDF in a frame. |
| `embed` | The player of the source, for example YouTube, in a sandboxed frame. The component shows embeds with `https://` URLs only. |
| `link` | A link that opens in a new tab. |
| `none` | An icon, the name, and a **Download** button for files. |

```tsx
<FilePreview entry={entry} />
```

`FilePreview` also works without a `CabinetProvider`.

### Custom previews for a source

To show entries of a source in your own way, give a component for the source name. The browser, the picker, and `FilePreview` then use your component for entries of that source.

This example shows entries of an app source `acme-music` with the player of that service:

```tsx
import { CabinetProvider, createClient, type EntryData } from '@laravel-cabinet/react';

function AcmeMusicPreview({ entry }: { entry: EntryData }) {
  const track = entry.preview.type === 'link' ? entry.preview.url.split(':').pop() : undefined;
  return (
    <iframe
      title={entry.info.title ?? entry.name}
      src={`https://player.acme-music.example/track/${track}`}
      sandbox="allow-scripts allow-same-origin"
      style={{ width: '100%', height: 152, border: 0 }}
    />
  );
}

const cabinet = createClient();

export function App({ children }: { children: React.ReactNode }) {
  return (
    <CabinetProvider client={cabinet} previews={{ 'acme-music': AcmeMusicPreview }}>
      {children}
    </CabinetProvider>
  );
}
```

## Theming

All components use CSS variables on the `.cab-root` element. To change the theme, set the variables in your stylesheet:

```css
.cab-root {
  --cab-accent: #0f766e;
  --cab-selected: #ccfbf1;
  --cab-radius: 4px;
  --cab-font: 'Inter', sans-serif;
}
```

| Variable | Use |
| --- | --- |
| `--cab-bg` | Background. |
| `--cab-fg` | Text. |
| `--cab-muted` | Secondary text and icons. |
| `--cab-border` | Borders. |
| `--cab-accent` | Buttons, focus rings, selection borders, and folder icons. |
| `--cab-accent-fg` | Text on the accent color. |
| `--cab-selected` | Background of selected items and drop targets. |
| `--cab-radius` | Corner radius. |
| `--cab-font` | Font family. |
| `--cab-shadow` | Shadow of menus, dialogs, and the uploads tray. |

The `theme` prop of `CabinetProvider` sets the color scheme:

- `'light'` (default): the light colors.
- `'dark'`: the dark colors.
- `'auto'`: the dark colors when the system uses dark mode.

All class names start with `cab-`. Below 720 px, the details panel is below the folder contents.

## Hooks

Use the hooks to make your own components. All hooks need a `CabinetProvider`.

| Hook | Returns |
| --- | --- |
| `useCabinet()` | `{ client, previews, theme }` from the provider. |
| `useFolder(path, { search })` | `{ listing, loading, error, refresh }`. During a reload, `listing` keeps the last listing. |
| `useUpload(folder, { onSettled })` | `{ upload(files, folder?), uploads, clear() }`. Each upload has `progress`, `status`, `error`, and `cancel()`. |
| `useSelection(mode)` | `{ keys, isSelected, select(key, order, { toggle, range }), set, clear }`. |

```tsx
import { useFolder } from '@laravel-cabinet/react';

export function LogoList() {
  const { listing, loading, error } = useFolder('crm/contacts/42/logos');
  if (error) return <p>{error.message}</p>;
  if (!listing || loading) return <p>Loading</p>;
  return (
    <ul>
      {listing.entries.map((entry) => (
        <li key={entry.id}>{entry.name}</li>
      ))}
    </ul>
  );
}
```

## Client

You can also use the client directly. Each method returns a promise.

| Method | Request |
| --- | --- |
| `list(path, { search, signal })` | `GET /folders?path=…&search=…` |
| `createFolder(parent, name)` | `POST /folders` |
| `renameFolder(path, name)` | `PATCH /folders` |
| `moveFolder(path, parent)` | `PATCH /folders`. Use `''` for the root. |
| `deleteFolder(path)` | `DELETE /folders?path=…` |
| `upload(folder, file, { onProgress, signal })` | `POST /entries` (multipart) |
| `addLink(folder, url, name?)` | `POST /links` |
| `entry(id)` | `GET /entries/{id}`. Returns the entry and its usages. |
| `updateEntry(id, update)` | `PATCH /entries/{id}` with `{ name }`, `{ folder }`, `{ to_root: true }`, or `{ position }` |
| `copyEntry(id, folder)` | `POST /entries/{id}/copies` |
| `deleteEntry(id)` | `DELETE /entries/{id}` |

If a request fails, the method throws a `CabinetError` with these fields:

- `status`: the HTTP status. `0` means a network error.
- `message`: the message from the server, for example "this folder accepts image, not pdf".
- `errors`: the validation errors, if the server sends them.

```ts
import { CabinetError, createClient } from '@laravel-cabinet/react';

const cabinet = createClient();

try {
  await cabinet.addLink('crm/contacts/42/logos', 'https://globex.example/brochure.pdf');
} catch (error) {
  if (error instanceof CabinetError && error.status === 422) {
    console.warn(error.message);
  }
}
```

## Types

The package exports the types of the API: `EntryData`, `Listing`, `FolderInfo`, `Breadcrumb`, `Rules`, `Preview`, `ExternalInfo`, `Kind`, `Stored`, `EntryDetails`, and `EntryUpdate`. The field names are the same as in the JSON, in snake case.

## Development

```sh
npm install
npm run typecheck
npm test
npm run build
```

The build writes `dist/index.js`, the type declarations, and `dist/styles.css`.

## License

MIT
