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
}

export type FolderKind = 'fixed' | 'model' | 'structure' | 'dynamic';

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

export interface Listing {
  folder: FolderInfo;
  breadcrumbs: Breadcrumb[];
  folders: FolderInfo[];
  entries: EntryData[];
  rules: Rules;
}

/** What uploading a file or adding a link returns. */
export interface Stored {
  entry: EntryData;
  /** The IDs of the entries that a `single` folder dropped for the new one. */
  replaced: string[];
}

/** What `GET /entries/{id}` returns. */
export interface EntryDetails {
  entry: EntryData;
  /** The other entries with the same file, item, or model. */
  usages: EntryData[];
}

export type EntryUpdate = { name: string } | { folder: string } | { to_root: true } | { position: number };
