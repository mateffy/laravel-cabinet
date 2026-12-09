export type Kind =
  | 'image'
  | 'video'
  | 'audio'
  | 'pdf'
  | 'document'
  | 'spreadsheet'
  | 'presentation'
  | 'archive'
  | 'text'
  | 'link'
  | 'record'
  | 'other';

export interface Rules {
  accepts: Kind[];
  sources: string[];
  max_bytes: number | null;
  single: boolean;
  variants: string[];
}

export interface ExternalInfo {
  title: string | null;
  author: string | null;
  thumbnail: string | null;
  duration: number | null;
  url: string | null;
}

export type Preview =
  | { type: 'image'; url: string }
  | { type: 'video'; url: string; mime: string }
  | { type: 'audio'; url: string; mime: string }
  | { type: 'pdf'; url: string }
  | { type: 'embed'; url: string; aspect: number | null }
  | { type: 'link'; url: string }
  | { type: 'none' };

/** The state of the copy of a remote file. */
export type SyncState = 'pending' | 'ready' | 'missing' | 'failed';

export interface SyncInfo {
  state: SyncState;
  /** The ID of the connection. */
  connection: string;
  synced_at: string | null;
  /** The remote version, such as an etag. */
  version: string | null;
}

export interface EntryData {
  id: string;
  folder: string;
  name: string;
  kind: Kind;
  source: string;
  size: number | null;
  mime: string | null;
  url: string | null;
  download_url: string | null;
  variants: Record<string, string>;
  preview: Preview;
  info: ExternalInfo;
  position: number;
  created_at: string;
  /** Set for remote entries only. */
  sync: SyncInfo | null;
  /** Extra fields from the app (`extra` on the server). */
  extra: Record<string, unknown>;
}

export type FolderKind = 'fixed' | 'model' | 'structure' | 'dynamic' | 'mount' | 'feed';

export interface FolderInfo {
  path: string;
  name: string;
  label: string;
  kind: FolderKind;
  editable: boolean;
}

export interface Breadcrumb {
  path: string;
  label: string;
}

/** A file or folder in an external system, before it becomes an entry. */
export interface RemoteItemData {
  id: string;
  parent: string | null;
  name: string;
  folder: boolean;
  kind: Kind;
  mime: string | null;
  size: number | null;
  version: string | null;
  modified: string | null;
  web_url: string | null;
  /** The ID of the connection. */
  connection: string;
  thumbnail_url: string | null;
  /** The ID of the entry for this item, when one exists. */
  entry_id: string | null;
}

export type ActionInputType = 'text' | 'textarea' | 'select' | 'folder';

export interface ActionOption {
  value: string;
  label: string;
}

export interface ActionInput {
  name: string;
  label: string;
  type: ActionInputType;
  /** The choices of a `select` input. */
  options?: ActionOption[] | null;
}

/** A server action that the browser shows in its context menu. */
export interface ActionInfo {
  name: string;
  label: string;
  /** A name from the icon set, or a URL. */
  icon: string | null;
  kinds: Kind[];
  sources: string[];
  /** The action works on a selection of more than one entry. */
  many: boolean;
  /** A question to ask before the action runs. */
  confirm: string | null;
  danger: boolean;
  input: ActionInput[];
}

/** What `POST /actions/{action}` returns. */
export interface ActionResult {
  message: string | null;
  refresh: boolean;
  download_url: string | null;
  redirect_url: string | null;
  entries: EntryData[];
}

export interface Listing {
  folder: FolderInfo;
  breadcrumbs: Breadcrumb[];
  folders: FolderInfo[];
  entries: EntryData[];
  rules: Rules;
  /** The files of a mount or feed. Empty outside mounts. */
  remote: RemoteItemData[];
  /** Give it to `list` to get the next page. `null` on the last page. */
  cursor: string | null;
  /** The server actions for this folder. */
  actions: ActionInfo[];
}

/** What uploading a file, adding a link, or using a remote file returns. */
export interface Stored {
  entry: EntryData;
  /** The IDs of the entries that a `single` folder dropped for the new one. */
  replaced: string[];
}

/** A use of an entry by a model of the app. */
export interface ReferenceData {
  model_type: string;
  model_key: string;
  role: string;
  position: number;
  title: string | null;
  url: string | null;
}

/** What `GET /entries/{id}` returns. */
export interface EntryDetails {
  entry: EntryData;
  references: ReferenceData[];
}

export type EntryUpdate = { name: string } | { folder: string } | { to_root: true } | { position: number };

export type ConnectionState = 'active' | 'failed' | 'disconnected';

export type ConnectorCapability = 'thumbnails' | 'changes' | 'feeds' | 'search' | 'oauth';

export interface SyncPolicy {
  on_change: 'update' | 'keep';
  on_delete: 'keep' | 'detach' | 'delete';
}

/** A connection to an external system. It never has credentials. */
export interface ConnectionData {
  id: string;
  connector: string;
  name: string;
  mount: string;
  state: ConnectionState;
  error: string | null;
  synced_at: string | null;
  policy: SyncPolicy;
  rules: Rules | null;
  capabilities: ConnectorCapability[];
}

/** The body of `POST /connections`. */
export interface NewConnection {
  connector: string;
  name: string;
  mount: string;
  config: Record<string, unknown>;
  credentials: Record<string, unknown>;
  rules?: Partial<Rules>;
  policy?: Partial<SyncPolicy>;
}

/** The body of `PATCH /connections/{id}`. */
export interface ConnectionUpdate {
  name?: string;
  rules?: Partial<Rules> | null;
  policy?: Partial<SyncPolicy>;
}
