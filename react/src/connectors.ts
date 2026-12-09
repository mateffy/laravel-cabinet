/** A field of the connect form. */
export interface ConnectorField {
  /** The key in `config` or `credentials`. */
  name: string;
  label: string;
  type?: 'text' | 'password' | 'number' | 'url' | 'textarea';
  required?: boolean;
  placeholder?: string;
}

/** What the connect form needs to know about a connector. */
export interface ConnectorInfo {
  /** The connector name, such as `dropbox`. */
  name: string;
  label: string;
  /** OAuth connectors connect through `GET /connections/connect/{connector}`. */
  oauth: boolean;
  /** Settings that are stored as they are, such as a host. */
  config: ConnectorField[];
  /** Secrets. The server encrypts them and never sends them back. */
  credentials: ConnectorField[];
}

const host = (port: string): ConnectorField[] => [
  { name: 'host', label: 'Host', required: true, placeholder: 'files.acme.example' },
  { name: 'port', label: 'Port', type: 'number', placeholder: port },
  { name: 'username', label: 'User name', required: true },
  { name: 'root', label: 'Folder on the server', placeholder: '/' },
];

/** The connectors of cabinet 2, with the fields of their connect form. */
export const builtinConnectors: ConnectorInfo[] = [
  { name: 'graph', label: 'Microsoft 365', oauth: true, config: [], credentials: [] },
  { name: 'google', label: 'Google Drive', oauth: true, config: [], credentials: [] },
  { name: 'dropbox', label: 'Dropbox', oauth: true, config: [], credentials: [] },
  {
    name: 'sftp',
    label: 'SFTP',
    oauth: false,
    config: host('22'),
    credentials: [
      { name: 'password', label: 'Password', type: 'password' },
      { name: 'private_key', label: 'Private key', type: 'textarea' },
    ],
  },
  { name: 'ftp', label: 'FTP', oauth: false, config: host('21'), credentials: [{ name: 'password', label: 'Password', type: 'password' }] },
  {
    name: 'webdav',
    label: 'WebDAV',
    oauth: false,
    config: [
      { name: 'url', label: 'URL', type: 'url', required: true, placeholder: 'https://dav.acme.example/files' },
      { name: 'username', label: 'User name', required: true },
    ],
    credentials: [{ name: 'password', label: 'Password', type: 'password', required: true }],
  },
  {
    name: 's3',
    label: 'Amazon S3',
    oauth: false,
    config: [
      { name: 'bucket', label: 'Bucket', required: true },
      { name: 'region', label: 'Region', required: true, placeholder: 'eu-central-1' },
      { name: 'endpoint', label: 'Endpoint', type: 'url', placeholder: 'https://s3.eu-central-1.amazonaws.com' },
      { name: 'root', label: 'Prefix' },
    ],
    credentials: [
      { name: 'key', label: 'Access key ID', required: true },
      { name: 'secret', label: 'Secret access key', type: 'password', required: true },
    ],
  },
];

/** A mount path from a connection name, such as `connections/marketing-drive`. */
export function mountFor(parent: string, name: string): string {
  const slug = name
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}_]+/gu, '-')
    .replace(/^-+|-+$/g, '');
  return parent === '' ? slug : `${parent}/${slug}`;
}
