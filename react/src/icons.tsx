import type { ReactNode, SVGProps } from 'react';
import type { Kind } from './types';

type IconProps = SVGProps<SVGSVGElement>;

function Svg({ children, ...props }: IconProps & { children: ReactNode }) {
  return (
    <svg
      viewBox="0 0 24 24"
      width="1em"
      height="1em"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.75}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
      {...props}
    >
      {children}
    </svg>
  );
}

const folderPath = 'M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z';
const pagePath = 'M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z';

export const FolderIcon = (props: IconProps) => (
  <Svg {...props}>
    <path d={folderPath} />
  </Svg>
);

export const LockedFolderIcon = (props: IconProps) => (
  <Svg {...props}>
    <path d={folderPath} />
    <rect x="9.5" y="12" width="5" height="4" rx="0.5" />
    <path d="M10.5 12v-1.25a1.5 1.5 0 0 1 3 0V12" />
  </Svg>
);

function Page({ children, ...props }: IconProps & { children?: ReactNode }) {
  return (
    <Svg {...props}>
      <path d={pagePath} />
      <path d="M14 3v5h5" />
      {children}
    </Svg>
  );
}

const kindIcons: Record<Kind, (props: IconProps) => ReactNode> = {
  image: (props) => (
    <Svg {...props}>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <circle cx="9" cy="10" r="1.75" />
      <path d="m21 16-5-5-9 9" />
    </Svg>
  ),
  video: (props) => (
    <Svg {...props}>
      <rect x="3" y="5" width="13" height="14" rx="2" />
      <path d="m16 10 5-3v10l-5-3z" />
    </Svg>
  ),
  audio: (props) => (
    <Svg {...props}>
      <path d="M9 18V5l11-2v13" />
      <circle cx="6.5" cy="18" r="2.5" />
      <circle cx="17.5" cy="16" r="2.5" />
    </Svg>
  ),
  pdf: (props) => (
    <Page {...props}>
      <path d="M8.5 16v-4h1.25a1.25 1.25 0 0 1 0 2.5H8.5M13 12v4h.75a1.5 1.5 0 0 0 1.5-1.5v-1a1.5 1.5 0 0 0-1.5-1.5z" />
    </Page>
  ),
  document: (props) => (
    <Page {...props}>
      <path d="M8.5 12.5h7M8.5 16h7" />
    </Page>
  ),
  spreadsheet: (props) => (
    <Page {...props}>
      <path d="M8 12h8v5H8zM8 14.5h8M12 12v5" />
    </Page>
  ),
  presentation: (props) => (
    <Svg {...props}>
      <rect x="3" y="4" width="18" height="12" rx="1.5" />
      <path d="M12 16v4M8 20h8" />
    </Svg>
  ),
  archive: (props) => (
    <Svg {...props}>
      <rect x="3" y="4" width="18" height="5" rx="1" />
      <path d="M5 9v9a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9M10 13h4" />
    </Svg>
  ),
  text: (props) => (
    <Page {...props}>
      <path d="M8.5 12h7M8.5 15h7M8.5 18h4" />
    </Page>
  ),
  link: (props) => <LinkIcon {...props} />,
  record: (props) => (
    <Svg {...props}>
      <rect x="3" y="5" width="18" height="14" rx="2" />
      <circle cx="9" cy="11" r="2" />
      <path d="M6 16a3 3 0 0 1 6 0M14.5 10h3.5M14.5 13.5h3.5" />
    </Svg>
  ),
  other: (props) => <Page {...props} />,
};

export function KindIcon({ kind, ...props }: IconProps & { kind: Kind }) {
  const Icon = kindIcons[kind];
  return <Icon {...props} />;
}

export const UploadIcon = (props: IconProps) => (
  <Svg {...props}>
    <path d="M12 15V4M7 9l5-5 5 5M4 15v3a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3" />
  </Svg>
);

export const LinkIcon = (props: IconProps) => (
  <Svg {...props}>
    <path d="M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1" />
    <path d="M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1" />
  </Svg>
);

export const NewFolderIcon = (props: IconProps) => (
  <Svg {...props}>
    <path d={folderPath} />
    <path d="M12 10.5v5M9.5 13h5" />
  </Svg>
);

export const GridIcon = (props: IconProps) => (
  <Svg {...props}>
    <rect x="4" y="4" width="6.5" height="6.5" rx="1" />
    <rect x="13.5" y="4" width="6.5" height="6.5" rx="1" />
    <rect x="4" y="13.5" width="6.5" height="6.5" rx="1" />
    <rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1" />
  </Svg>
);

export const ListIcon = (props: IconProps) => (
  <Svg {...props}>
    <path d="M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01" />
  </Svg>
);

export const SearchIcon = (props: IconProps) => (
  <Svg {...props}>
    <circle cx="11" cy="11" r="6.5" />
    <path d="m20 20-4.4-4.4" />
  </Svg>
);

export const MoreIcon = (props: IconProps) => (
  <Svg {...props}>
    <path d="M5 12h.01M12 12h.01M19 12h.01" strokeWidth={3} />
  </Svg>
);

export const CloseIcon = (props: IconProps) => (
  <Svg {...props}>
    <path d="M6 6l12 12M18 6 6 18" />
  </Svg>
);

export const PlayIcon = (props: IconProps) => (
  <Svg {...props} fill="currentColor" stroke="none">
    <path d="M8 5.5v13a1 1 0 0 0 1.5.86l11-6.5a1 1 0 0 0 0-1.72l-11-6.5A1 1 0 0 0 8 5.5z" />
  </Svg>
);

export const DownloadIcon = (props: IconProps) => (
  <Svg {...props}>
    <path d="M12 4v11M7 10l5 5 5-5M4 15v3a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3" />
  </Svg>
);

export const DragIcon = (props: IconProps) => (
  <Svg {...props}>
    <path d="M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01" strokeWidth={3} />
  </Svg>
);
