import type { ConnectionState, Kind, SyncState } from './types';

/** All texts of the components. Give some or all of them to translate the UI. */
export interface Labels {
  files: string;
  folderPath: string;
  cancel: string;
  close: string;
  dismiss: string;
  tryAgain: string;
  somethingWentWrong: string;

  newFolder: string;
  newFolderName: string;
  upload: string;
  addLink: string;
  linkPlaceholder: string;
  linkLabel: string;
  add: string;
  search: string;
  searchLabel: string;
  view: string;
  grid: string;
  list: string;

  name: string;
  kind: string;
  size: string;
  added: string;
  type: string;
  source: string;
  folder: string;
  kindName: (kind: Kind) => string;
  fixedFolder: string;
  mountFolder: string;
  feedFolder: string;
  remoteFile: string;
  empty: string;
  emptyHint: string;
  emptyReadOnly: string;
  noMatch: (search: string) => string;
  loadMore: string;
  actionsFor: (name: string) => string;
  newName: string;

  open: string;
  openOnline: string;
  rename: string;
  download: string;
  move: string;
  duplicate: string;
  delete: string;
  use: string;
  copyToCabinet: string;
  refresh: string;
  detach: string;

  deleteOne: (name: string) => string;
  deleteMany: (count: number) => string;
  deleteFoldersWarning: string;
  cannotUndo: string;
  moveTitle: (count: number) => string;
  duplicateTitle: (count: number) => string;
  copyToCabinetTitle: (count: number) => string;
  useTitle: (count: number) => string;
  targetFolder: string;
  moveHere: string;
  duplicateHere: string;
  copyHere: string;
  addHere: string;
  run: string;
  required: string;
  noFolders: string;

  details: string;
  sync: string;
  synced: string;
  original: string;
  usedIn: string;
  referenceTitle: (modelType: string, modelKey: string) => string;
  role: (role: string) => string;
  syncState: (state: SyncState) => string;

  uploads: string;
  clear: string;
  done: string;
  canceled: string;
  failed: string;
  uploading: (name: string) => string;
  cancelUpload: (name: string) => string;

  chooseFile: string;
  chooseFiles: string;
  pick: string;
  selected: (count: number, max: number | undefined) => string;
  replaceFile: string;
  remove: (name: string) => string;

  connections: string;
  connect: string;
  connectTitle: string;
  connector: string;
  connectionName: string;
  mount: string;
  syncNow: string;
  syncStarted: string;
  removeConnection: string;
  removeConnectionTitle: (name: string) => string;
  removeConnectionText: string;
  deleteEntries: string;
  connectionState: (state: ConnectionState) => string;
  lastSynced: (date: string) => string;
  neverSynced: string;
  noConnections: string;
  continueTo: (connector: string) => string;
}

export const defaultLabels: Labels = {
  files: 'Files',
  folderPath: 'Folder path',
  cancel: 'Cancel',
  close: 'Close',
  dismiss: 'Dismiss',
  tryAgain: 'Try again',
  somethingWentWrong: 'Something went wrong.',

  newFolder: 'New folder',
  newFolderName: 'New folder',
  upload: 'Upload',
  addLink: 'Add link',
  linkPlaceholder: 'Paste a URL or a URI',
  linkLabel: 'Link to add',
  add: 'Add',
  search: 'Search',
  searchLabel: 'Search this folder',
  view: 'View',
  grid: 'Grid',
  list: 'List',

  name: 'Name',
  kind: 'Kind',
  size: 'Size',
  added: 'Added',
  type: 'Type',
  source: 'Source',
  folder: 'Folder',
  kindName: (kind) => kind,
  fixedFolder: 'Fixed folder',
  mountFolder: 'Connected folder',
  feedFolder: 'Feed',
  remoteFile: 'Remote file',
  empty: 'This folder is empty.',
  emptyHint: 'Drop files here, paste a link, or use Upload.',
  emptyReadOnly: 'There are no files here.',
  noMatch: (search) => `Nothing here matches “${search}”.`,
  loadMore: 'Load more',
  actionsFor: (name) => `Actions for ${name}`,
  newName: 'New name',

  open: 'Open',
  openOnline: 'Open original',
  rename: 'Rename',
  download: 'Download',
  move: 'Move to…',
  duplicate: 'Duplicate…',
  delete: 'Delete',
  use: 'Add to folder…',
  copyToCabinet: 'Copy to cabinet…',
  refresh: 'Refresh',
  detach: 'Detach',

  deleteOne: (name) => `Delete “${name}”?`,
  deleteMany: (count) => `Delete ${count} items?`,
  deleteFoldersWarning: 'Everything inside the folders is deleted too.',
  cannotUndo: 'You cannot undo this.',
  moveTitle: (count) => (count === 1 ? 'Move 1 item' : `Move ${count} items`),
  duplicateTitle: (count) => (count === 1 ? 'Duplicate 1 file' : `Duplicate ${count} files`),
  copyToCabinetTitle: (count) => (count === 1 ? 'Copy 1 file to cabinet' : `Copy ${count} files to cabinet`),
  useTitle: (count) => (count === 1 ? 'Add 1 file to a folder' : `Add ${count} files to a folder`),
  targetFolder: 'Folder',
  moveHere: 'Move here',
  duplicateHere: 'Duplicate here',
  copyHere: 'Copy here',
  addHere: 'Add here',
  run: 'Run',
  required: 'Fill in this field.',
  noFolders: 'This folder has no subfolders.',

  details: 'Details',
  sync: 'Sync',
  synced: 'Synced',
  original: 'Original',
  usedIn: 'Used in',
  referenceTitle: (modelType, modelKey) => `${modelType} ${modelKey}`,
  role: (role) => role,
  syncState: (state) => ({ pending: 'Copying', ready: 'Synced', missing: 'Missing', failed: 'Sync failed' })[state],

  uploads: 'Uploads',
  clear: 'Clear',
  done: 'Done',
  canceled: 'Canceled',
  failed: 'Failed',
  uploading: (name) => `Uploading ${name}`,
  cancelUpload: (name) => `Cancel ${name}`,

  chooseFile: 'Choose a file',
  chooseFiles: 'Choose files',
  pick: 'Pick',
  selected: (count, max) => `${count} selected${max !== undefined && max > 1 ? ` · up to ${max}` : ''}`,
  replaceFile: 'Replace file',
  remove: (name) => `Remove ${name}`,

  connections: 'Connections',
  connect: 'Connect',
  connectTitle: 'Connect an account',
  connector: 'Service',
  connectionName: 'Name',
  mount: 'Folder',
  syncNow: 'Sync now',
  syncStarted: 'The sync started.',
  removeConnection: 'Remove',
  removeConnectionTitle: (name) => `Remove “${name}”?`,
  removeConnectionText: 'The files that are in use stay in cabinet as local files.',
  deleteEntries: 'Delete the files that are in use too',
  connectionState: (state) => ({ active: 'Active', failed: 'Failed', disconnected: 'Disconnected' })[state],
  lastSynced: (date) => `Synced ${date}`,
  neverSynced: 'Not synced yet',
  noConnections: 'There are no connections.',
  continueTo: (connector) => `Continue to ${connector}`,
};
