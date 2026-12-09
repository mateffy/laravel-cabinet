# @laravel-cabinet/react

React components for laravel-cabinet. The package has a file browser, a file picker dialog, a form field, a preview component, and a panel for connections to external systems.

The components use the HTTP API of cabinet 2. Two backends have this API:

- the Rust crate `laravel-cabinet` 0.2, and
- the PHP package `mateffy/laravel-cabinet` 2.0.

## Requirements

- React 19 and React DOM 19.
- An app that uses one of the two backends with its HTTP routes on (`CABINET_ROUTES=true`, the default).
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

### Provider props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `client` | `CabinetClient` | — | The client from `createClient`. |
| `theme` | `'light' \| 'dark' \| 'auto'` | `'light'` | The color scheme. |
| `actions`, `hideActions`, `slots`, `components`, `previews`, `on`, `labels` | | | The customization for all components inside. Refer to [Customization](#customization). |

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
- Folders first, then entries, then the remote files of a mount. A fixed folder shows a lock icon. A mount shows a cloud icon. A feed shows a clock icon.
- A badge on entries that need attention: a copy that is pending, a remote file that is missing, or a copy that failed.
- A details panel for one selected entry. The panel shows a preview, the file data, the sync state, and the models that use the entry ("Used in").
- A **Load more** button when the server sends the folder in pages.
- A tray with the progress of each upload.
- Messages from the server, in messages that the user can close.

### Props

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `root` | `string` | `''` | The highest folder that the user can open. |
| `path` | `string` | — | The folder to show. Use it with `onPathChange` to control the browser. |
| `onPathChange` | `(path: string) => void` | — | Called when the user opens a folder. |
| `view` | `'grid' \| 'list'` | `'grid'` | The view at the start. The toolbar changes it. |
| `thumbnail` | `string` | first variant | The image variant for tiles. |
| `selectable` | `'none' \| 'single' \| 'multiple'` | `'multiple'` | How many items the user can select. |
| `accept` | `Kind[]` | all kinds | The kinds of entries and remote files that the user can select. Other items are dimmed. |
| `onSelectionChange` | `(entries: EntryData[], remote: RemoteItemData[]) => void` | — | Called with the selected entries and the selected remote files. Folders are not included. |
| `onOpen` | `(entry: EntryData) => void` | preview dialog | Called when the user opens an entry. |
| `onOpenRemote` | `(item: RemoteItemData) => void` | preview dialog | Called when the user opens a remote file. |
| `height` | `number \| string` | — | The height of the browser. |
| `className` | `string` | — | A class for the root element. |
| `actions`, `hideActions`, `slots`, `components`, `previews`, `on`, `labels` | | | The customization for this browser. Refer to [Customization](#customization). |

### Thumbnails

The browser uses the first image that it finds, in this sequence:

1. The variant that `thumbnail` names.
2. The first variant of the entry.
3. The image itself, for image entries.
4. The thumbnail from the source, for example of a YouTube video.

A remote file shows the thumbnail of the provider (`thumbnail_url`). If there is no image, the browser shows an icon for the kind. Video entries show a play badge. Remote files show a cloud badge.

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
| Double-click or Enter | Opens the folder, the entry, or the remote file. |
| Space | Adds the item to the selection, or removes it. |
| Arrow keys | Moves the focus to the next or previous item. |
| Cmd+A or Ctrl+A | Selects all items. |
| Escape | Clears the selection. |
| F2 | Starts to rename the item. Enter saves the name. Escape cancels. |
| Delete or Backspace | Asks to delete the selected items. |
| Right-click, the menu key, or Shift+F10 | Opens the menu. In the menu, the arrow keys, Home, and End move the focus. Escape closes the menu. |
| Cmd+V or Ctrl+V | Adds a link from a URL in the clipboard, or uploads files from the clipboard. |
| Drop files on the browser | Uploads the files to the current folder. |
| Drop files on a folder | Uploads the files to that folder. |
| Drag items to a folder or a breadcrumb | Moves the entries and folders to that folder. Remote files become entries in that folder. |

The user can rename, move, and delete only folders that have `editable: true`. For entries, the server decides. If the server refuses an action, the browser shows the message from the server.

### The menu

The menu shows the actions that apply to the clicked item. If the item is part of the selection, the actions apply to all selected items.

| Name | Label | Shows for |
| --- | --- | --- |
| `open` | **Open** | One item. |
| `open-online` | **Open original** | One remote file with a web URL. |
| `download` | **Download** | One entry with a file. |
| `use` | **Add to folder…** | Remote files. The user chooses a folder. |
| `rename` | **Rename** | One item that the user can change. |
| `move` | **Move to…** | Items that the user can change. The user chooses a folder. |
| `duplicate` | **Duplicate…** | Entries. The user chooses a folder. The copy has its own file. |
| `copy-to-cabinet` | **Copy to cabinet…** | Remote entries. The user chooses a folder. The copy is a local entry. |
| `refresh` | **Refresh** | Remote entries and source items, such as YouTube videos. |
| `detach` | **Detach** | Remote entries. The entry becomes a local entry and does not sync again. |
| server actions | from the server | Refer to [Server actions](#server-actions). |
| client actions | from `actions` | Refer to [Client actions](#client-actions). |
| `delete` | **Delete** | Items that the user can change. |

`copy-to-cabinet`, `refresh`, and `detach` run on the server with `POST /actions/{name}`. The other built-in actions use their own routes.

The server lists its actions in `Listing.actions`. If that list contains a built-in name, the menu shows only the built-in actions that the list contains. An app can thus remove a built-in action on the server. To hide an action in one place only, give its name in `hideActions`.

## Mounts and feeds

A connection shows the files of an external system, such as SharePoint or Dropbox, in a mount folder, for example `connections/marketing`. A feed is a virtual folder of a mount, for example `connections/marketing/@recent`.

In a mount or a feed, the browser:

- shows remote folders as folders, and remote files with the thumbnail of the provider;
- shows a remote file that already has an entry as that entry, with its sync badge;
- does not show **New folder**, **Upload**, and **Add link**, because mounts are read-only;
- reloads the folder every 5 seconds while a copy is pending.

A remote file becomes an entry when the user:

- picks it in a `FilePicker` or a `FileInput`,
- drags it to a folder or a breadcrumb, or
- selects **Add to folder…** in the menu.

The browser then sends `POST /remote-entries`. The server copies the bytes in the background. Until the copy is ready, the entry shows the thumbnail of the provider and the badge **Copying**.

Remote files can also go from one browser to a different browser on the same page. The drag data has the type `application/x-cabinet-remote`.

```tsx
<div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 16 }}>
  <FileBrowser root="connections" path="connections/marketing" />
  <FileBrowser root="crm/contacts/42" />
</div>
```

## Server actions

The server sends the actions of a folder in `Listing.actions`. The browser shows an action in the menu of an entry when these conditions are true:

- `kinds` is empty, or contains the kind of each entry.
- `sources` is empty, or contains the source of each entry.
- For more than one entry, `many` is `true`.
- The name is not in `hideActions`.

When the action has `confirm` or `input`, the browser shows a dialog first. The dialog shows the question and a field for each input:

| `type` | Field |
| --- | --- |
| `text` | A text field. |
| `textarea` | A text area. |
| `select` | A list with the `options`. The first option is the default. |
| `folder` | A folder chooser. |

The browser then sends `POST /actions/{name}` with `{ entries, input }` and applies the `ActionResult`:

- `message`: shows the message.
- `refresh`: loads the folder again.
- `download_url`: starts a download.
- `redirect_url`: opens the URL in the window.

If the server returns 422, the dialog stays open and shows the errors next to the fields. The error keys are `input.{name}` or `{name}`.

An example of an `ActionInfo` from the server:

```json
{
  "name": "send-to-client",
  "label": "Send to client",
  "icon": "external",
  "kinds": [],
  "sources": [],
  "many": true,
  "confirm": "The client gets an email with a download link.",
  "danger": false,
  "input": [
    { "name": "channel", "label": "Channel", "type": "select", "options": [{ "value": "mail", "label": "Email" }] }
  ]
}
```

## File picker

`FilePicker` is a dialog with a file browser. The **Pick** button is disabled until the selection is valid. A double-click on an entry or a remote file picks only that item.

If the user picks remote files, the picker sends `POST /remote-entries` for each file first. `onPick` then gets entries only. If the server refuses a file, for example because of the rules of the folder, the picker stays open and shows the message.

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
| `max` | `number` | The maximum number of items. With `1`, the user can select one item only. |
| `title` | `string` | The title of the dialog. |
| `thumbnail` | `string` | The image variant for tiles. |
| `actions`, `hideActions`, `slots`, `components`, `previews`, `on`, `labels` | | The customization for this picker and its browser. |

## Form field

`FileInput` shows the chosen entries as cards. Each card has a remove button. **Choose files** opens a `FilePicker`. To change the sequence, drag a card, or focus a card and push Alt and an arrow key.

Use `FileInput` for a reference role of a model, for example the gallery of a listing. The field keeps a list of entries. The server receives the entry IDs in the sequence that the user set, and syncs the role with them. Remote files that the user picks become entries before they go into the list.

If you set `name`, the field adds one hidden input `name[]` for each entry ID. A normal form post then sends the IDs.

```tsx
<form method="post" action="/listings/7">
  <FileInput name="gallery" label="Gallery" value={gallery} onChange={setGallery} accept={['image']} max={12} />
  <button type="submit">Save</button>
</form>
```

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
| `actions`, `hideActions`, `slots`, `components`, `previews`, `on`, `labels` | | The customization for this field and its picker. |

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
| `none` | The thumbnail or an icon, the name, and a **Download** button for files. |

```tsx
<FilePreview entry={entry} />
```

`FilePreview` also works without a `CabinetProvider`. It takes the customization props too.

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

A preview for a source wins over the `Preview` component. The `Preview` component wins over the built-in view.

## Connections

`ConnectionsPanel` lists the connections of the app. For each connection, it shows the name, the service, the mount folder, the state, the last sync, and the last error. The user can:

- connect a new account with **Connect**,
- start a sync with **Sync now**,
- remove a connection with **Remove**. The user can also delete the entries that were used from the connection. If the user does not do this, the entries stay as local entries.

```tsx
import { ConnectionsPanel } from '@laravel-cabinet/react';

export function Settings() {
  return <ConnectionsPanel mountParent="connections" />;
}
```

To connect, the user chooses a service, a name, and a mount folder. The panel makes the mount folder from the name, for example `connections/acme-dropbox`. The user can change it.

- OAuth services (`graph`, `google`, `dropbox`): the panel shows a link to `GET /connections/connect/{connector}?name=…&mount=…`. The server sends the user to the provider, and then back to `CABINET_CONNECTED_URL`.
- Other services (`sftp`, `ftp`, `webdav`, `s3`): the panel shows the fields of the service and sends `POST /connections` with `config` and `credentials`.

| Prop | Type | Default | Description |
| --- | --- | --- | --- |
| `connectors` | `ConnectorInfo[]` | `builtinConnectors` | The services that the user can connect, with their fields. |
| `mountParent` | `string` | `'connections'` | The folder for new mounts. |
| `className` | `string` | — | A class for the root element. |
| `actions`, `hideActions`, `slots`, `components`, `previews`, `on`, `labels` | | | The customization for this panel. |

To show fewer services, or a service of your app, give your own list:

```tsx
import { builtinConnectors, ConnectionsPanel, type ConnectorInfo } from '@laravel-cabinet/react';

const acmeDrive: ConnectorInfo = {
  name: 'acme-drive',
  label: 'Acme Drive',
  oauth: false,
  config: [{ name: 'team', label: 'Team', required: true }],
  credentials: [{ name: 'token', label: 'API token', type: 'password', required: true }],
};

<ConnectionsPanel connectors={[...builtinConnectors.filter((item) => item.name !== 'ftp'), acmeDrive]} />;
```

The built-in services send these keys:

| Service | `config` | `credentials` |
| --- | --- | --- |
| `graph`, `google`, `dropbox` | — (OAuth) | — (OAuth) |
| `sftp` | `host`, `port`, `username`, `root` | `password`, `private_key` |
| `ftp` | `host`, `port`, `username`, `root` | `password` |
| `webdav` | `url`, `username` | `password` |
| `s3` | `bucket`, `region`, `endpoint`, `root` | `key`, `secret` |

Empty fields are not sent. `port` is sent as a number.

## Customization

`CabinetProvider` and each component take the same customization props. The props of a component win over the props of the provider:

- `slots`, `components`, `previews`, `on`, and `labels` merge key by key. The key of the component wins.
- `actions` merge by name. The action of the component wins.
- `hideActions` add up. A component can hide more actions, but it cannot show an action that the provider hides.

A `FilePicker` gives its customization to its browser. A `FileInput` gives its customization to its picker.

### Client actions

A client action runs in the browser. It shows in the menu of entries.

```tsx
import { CabinetProvider, type ClientAction } from '@laravel-cabinet/react';

const copyLink: ClientAction = {
  name: 'copy-link',
  label: 'Copy link',
  icon: 'link',
  group: 'share',
  when: ({ entries }) => entries.every((entry) => entry.url !== null),
  run: async ({ entries, toast }) => {
    await navigator.clipboard.writeText(entries[0]!.url!);
    toast('The link is in the clipboard.');
  },
};

<CabinetProvider client={cabinet} actions={[copyLink]} hideActions={['duplicate']}>
  {children}
</CabinetProvider>;
```

| Field | Type | Description |
| --- | --- | --- |
| `name` | `string` | A unique name. `hideActions` uses it. |
| `label` | `string` | The text in the menu. |
| `icon` | `string` | A name from the icon set, or a URL. |
| `group` | `string` | Actions of one group stay together. A line separates the groups. |
| `danger` | `boolean` | Shows the action in red. |
| `many` | `boolean` | Shows the action for a selection of more than one entry. |
| `when` | `(ctx) => boolean` | Shows the action only when the function returns `true`. |
| `run` | `(ctx) => void \| Promise<void>` | Does the action. If it throws, the browser shows the message. |

`ctx` has these fields:

- `entries`: the entries of the action.
- `folder`: the folder that the browser shows.
- `client`: the client.
- `refresh()`: loads the folder again.
- `toast(message)`: shows a message.
- `openFolder(path)`: opens a folder in the browser.

### Hide actions

`hideActions` takes action names. It hides built-in actions, server actions, and client actions. When `rename` or `delete` is hidden, F2 and the Delete key do nothing too.

```tsx
<FileBrowser root="crm/contacts/42" hideActions={['delete', 'move', 'send-to-client']} />
```

### Slots

A slot is a component that the browser shows at a fixed place. Each slot gets the data of its place.

| Slot | Place | Props |
| --- | --- | --- |
| `toolbarStart` | The start of the toolbar. | `{ folder, selection, refresh }` |
| `toolbarEnd` | Before the search field. | `{ folder, selection, refresh }` |
| `detailsTop` | Above the preview in the details panel. | `{ entry, details }` |
| `detailsBottom` | Below "Used in" in the details panel. | `{ entry, details }` |
| `tileBadge` | On the image of a tile or row, next to the sync badge. | `{ item, view }` |
| `tileFooter` | Below the name of a tile or row. | `{ item, view }` |
| `empty` | Below the text of an empty folder. | `{ folder, search }` |
| `previewToolbar` | In the footer of the preview dialog. | `{ entry }` |
| `pickerFooter` | In the footer of the picker. | `{ entries, remote, close }` |
| `inputFooter` | Below the button of the form field. | `{ value, onChange, disabled }` |

`details` is `null` while the details load. `item` is a `BrowserItem`: `{ type: 'folder', folder }`, `{ type: 'entry', entry }`, or `{ type: 'remote', remote }`.

```tsx
<FileBrowser
  root="crm/contacts/42"
  slots={{
    toolbarEnd: ({ selection }) => (selection.length > 0 ? <span>{selection.length} selected</span> : null),
    tileBadge: ({ item }) => (item.type === 'entry' && item.entry.extra.approved ? <span title="Approved">✓</span> : null),
    detailsBottom: ({ entry }) => <a href={`/audit/${entry.id}`}>Show the history</a>,
  }}
/>
```

### Components

`components` replaces parts of the UI.

| Component | Props | Replaces |
| --- | --- | --- |
| `Icon` | `{ name, className }` | All icons. `name` is a name from the icon set, or a URL. |
| `Tile` | `ItemProps` | An item in the grid view. |
| `Row` | `ItemProps` | An item in the list view. |
| `Empty` | `{ folder, search }` | The text of an empty folder. |
| `Preview` | `{ entry }` | The built-in preview. |

`ItemProps` has `item`, `view`, `name`, `selected`, `disabled`, `dropping`, `thumbnail`, `attributes`, `rename`, `badges`, `footer`, and `onMore`. Spread `attributes` on the root element. The attributes make selection, the keyboard, dragging, and ARIA work.

```tsx
import { DefaultIcon, FileBrowser, type ItemProps } from '@laravel-cabinet/react';

function Tile({ name, thumbnail, attributes, rename, badges }: ItemProps) {
  return (
    <div {...attributes} className="my-tile">
      {thumbnail ? <img src={thumbnail} alt="" /> : null}
      {badges}
      <span>{rename ?? name}</span>
    </div>
  );
}

<FileBrowser
  root="crm/contacts/42"
  components={{
    Tile,
    Icon: ({ name, className }) => (name === 'folder' ? <MyFolderIcon className={className} /> : <DefaultIcon name={name} className={className} />),
  }}
/>;
```

A custom `Icon` must not render `Icon`. Use `DefaultIcon` for the built-in icons. `iconNames` lists the names of the built-in icons.

### Events

`on` takes callbacks. The callbacks do not change what the components do.

| Callback | Arguments | Called |
| --- | --- | --- |
| `added` | `(entries)` | After uploads, links, remote files, and duplicates. |
| `deleted` | `({ entries, folders })` | After a delete. |
| `updated` | `(entries)` | After a rename or a move of entries. |
| `opened` | `(entry)` | When the user opens an entry. |
| `selectionChanged` | `(entries, remote)` | When the selection changes. |
| `folderChanged` | `(path)` | When the user opens a folder. |
| `actionDone` | `(name, result, entries)` | After a server action or a client action. `result` is `null` for client actions. |
| `error` | `(error)` | When a request fails. `error` is a `CabinetError`. |

```tsx
<CabinetProvider client={cabinet} on={{ added: (entries) => analytics.track('files_added', { count: entries.length }) }}>
  {children}
</CabinetProvider>
```

### Labels

`labels` replaces the texts of the UI, for example for a translation. `defaultLabels` has all keys with the English texts. Some labels are functions, because they contain a value.

```tsx
import { CabinetProvider, type Labels } from '@laravel-cabinet/react';

const german: Partial<Labels> = {
  upload: 'Hochladen',
  newFolder: 'Neuer Ordner',
  delete: 'Löschen',
  deleteOne: (name) => `„${name}“ löschen?`,
  selected: (count) => `${count} ausgewählt`,
  syncState: (state) => ({ pending: 'Wird kopiert', ready: 'Synchron', missing: 'Fehlt', failed: 'Fehler' })[state],
};

<CabinetProvider client={cabinet} labels={german}>
  {children}
</CabinetProvider>;
```

Messages from the server are not labels. The server sends them in its own language.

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
| `--cab-subtle` | Background of thumbnails, hover states, and the rules line. |
| `--cab-accent` | Buttons, focus rings, selection borders, folder icons, and information messages. |
| `--cab-accent-fg` | Text on the accent color. |
| `--cab-selected` | Background of selected items, menu items, and drop targets. |
| `--cab-danger` | Delete buttons, failed sync states, and errors. |
| `--cab-warning` | The badge of missing remote files. |
| `--cab-success` | The state of active connections. |
| `--cab-radius` | Corner radius. |
| `--cab-font` | Font family. |
| `--cab-shadow` | Shadow of menus, dialogs, badges, and the uploads tray. |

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
| `useFolder(path, { search })` | `{ listing, loading, error, refresh, loadMore, loadingMore }`. During a reload, `listing` keeps the last listing. `loadMore()` adds the next page to `listing`. |
| `useUpload(folder, { onSettled })` | `{ upload(files, folder?), uploads, clear() }`. Each upload has `progress`, `status`, `error`, and `cancel()`. |
| `useSelection(mode)` | `{ keys, isSelected, select(key, order, { toggle, range }), set, clear }`. |
| `useConnections()` | `{ connections, error, refresh }`. |
| `useLabels()` | The labels of the nearest provider or component. |

```tsx
import { useFolder } from '@laravel-cabinet/react';

export function LogoList() {
  const { listing, loading, error, loadMore } = useFolder('crm/contacts/42/logos');
  if (error) return <p>{error.message}</p>;
  if (!listing || loading) return <p>Loading</p>;
  return (
    <>
      <ul>
        {listing.entries.map((entry) => (
          <li key={entry.id}>{entry.name}</li>
        ))}
      </ul>
      {listing.cursor && <button onClick={loadMore}>More</button>}
    </>
  );
}
```

## Client

You can also use the client directly. Each method returns a promise, except `connectUrl` and `thumbnailUrl`.

| Method | Request |
| --- | --- |
| `list(path, { search, cursor, signal })` | `GET /folders?path=…&search=…&cursor=…` |
| `createFolder(parent, name)` | `POST /folders` |
| `renameFolder(path, name)` | `PATCH /folders` |
| `moveFolder(path, parent)` | `PATCH /folders`. Use `''` for the root. |
| `deleteFolder(path)` | `DELETE /folders` with `{ path }` |
| `upload(folder, file, { onProgress, signal })` | `POST /entries` (multipart) |
| `addLink(folder, url, name?)` | `POST /links` |
| `addRemote(connection, item, folder?)` | `POST /remote-entries`. Returns the entry that exists, or a new entry. |
| `entry(id)` | `GET /entries/{id}`. Returns the entry and its references. |
| `updateEntry(id, update)` | `PATCH /entries/{id}` with `{ name }`, `{ folder }`, `{ to_root: true }`, or `{ position }` |
| `duplicateEntry(id, folder?)` | `POST /entries/{id}/duplicates` |
| `deleteEntry(id)` | `DELETE /entries/{id}` |
| `runAction(name, entryIds, input?)` | `POST /actions/{name}` with `{ entries, input }` |
| `connections()` | `GET /connections` |
| `createConnection(connection)` | `POST /connections` |
| `updateConnection(id, { name, rules, policy })` | `PATCH /connections/{id}` |
| `deleteConnection(id, { deleteEntries })` | `DELETE /connections/{id}` with `{ delete_entries }` |
| `syncConnection(id)` | `POST /connections/{id}/sync` |
| `connectUrl(connector, name, mount)` | The URL of `GET /connections/connect/{connector}?name=…&mount=…` |
| `thumbnailUrl(connection, item, size?)` | The URL of `GET /connections/{id}/thumbnails/{item}?size=…` |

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

The package exports the types of the API. The field names are the same as in the JSON, in snake case.

- Entries: `EntryData`, `EntryDetails`, `EntryUpdate`, `Stored`, `SyncInfo`, `SyncState`, `ReferenceData`, `ExternalInfo`, `Preview`, `Kind`.
- Folders: `Listing`, `FolderInfo`, `FolderKind`, `Breadcrumb`, `Rules`.
- Remote files and connections: `RemoteItemData`, `ConnectionData`, `ConnectionState`, `ConnectorCapability`, `NewConnection`, `ConnectionUpdate`, `SyncPolicy`.
- Actions: `ActionInfo`, `ActionInput`, `ActionInputType`, `ActionOption`, `ActionResult`.
- Customization: `Customization`, `ClientAction`, `ActionContext`, `Slots`, `Components`, `Handlers`, `Labels`, `BrowserItem`, `ItemProps`, `IconProps`, `ConnectorInfo`, `ConnectorField`.

## Upgrade from 0.1

- `EntryDetails.usages` is now `EntryDetails.references`. The details panel shows the models that use the entry.
- `copyEntry(id, folder)` is now `duplicateEntry(id, folder?)`. The route is `POST /entries/{id}/duplicates`.
- `onSelectionChange` gets a second argument with the selected remote files.
- `EntryData` has `sync` and `extra`. `Listing` has `remote`, `cursor`, and `actions`.
- `View` and `SourcePreviews` are still exported.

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
