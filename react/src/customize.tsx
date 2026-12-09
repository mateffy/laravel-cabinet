import { type ComponentType, createContext, type HTMLAttributes, type MouseEvent, type ReactNode, useContext, useMemo } from 'react';
import type { CabinetClient, CabinetError } from './client';
import { defaultLabels, type Labels } from './labels';
import type { ActionResult, EntryData, EntryDetails, FolderInfo, RemoteItemData } from './types';

/** Previews for entries of a source, by source name, such as `youtube`. */
export type SourcePreviews = Record<string, ComponentType<{ entry: EntryData }>>;

export type View = 'grid' | 'list';

/** A folder, an entry, or a remote file, as the browser shows it. The key is unique across all three. */
export type BrowserItem =
  | { type: 'folder'; key: string; folder: FolderInfo }
  | { type: 'entry'; key: string; entry: EntryData }
  | { type: 'remote'; key: string; remote: RemoteItemData; folder: string };

/** What a client action gets when it runs. */
export interface ActionContext {
  entries: EntryData[];
  /** The folder that the browser shows. */
  folder: FolderInfo | null;
  client: CabinetClient;
  refresh: () => void;
  toast: (message: string) => void;
  openFolder: (path: string) => void;
}

/** An action that runs in the browser. It shows in the context menu of entries. */
export interface ClientAction {
  name: string;
  label: string;
  /** A name from the icon set, or a URL. */
  icon?: string;
  /** Actions with the same group stay together in the menu. */
  group?: string;
  danger?: boolean;
  /** The action works on a selection of more than one entry. */
  many?: boolean;
  when?: (context: ActionContext) => boolean;
  run: (context: ActionContext) => void | Promise<void>;
}

export interface ToolbarSlotProps {
  folder: FolderInfo | null;
  selection: EntryData[];
  refresh: () => void;
}

export interface DetailsSlotProps {
  entry: EntryData;
  /** `null` while it loads. */
  details: EntryDetails | null;
}

export interface ItemSlotProps {
  item: BrowserItem;
  view: View;
}

export interface EmptySlotProps {
  folder: FolderInfo | null;
  search: string;
}

export interface PreviewSlotProps {
  entry: EntryData;
}

export interface PickerFooterSlotProps {
  entries: EntryData[];
  remote: RemoteItemData[];
  close: () => void;
}

export interface InputFooterSlotProps {
  value: EntryData[];
  onChange: (entries: EntryData[]) => void;
  disabled: boolean;
}

export interface Slots {
  toolbarStart: ComponentType<ToolbarSlotProps>;
  toolbarEnd: ComponentType<ToolbarSlotProps>;
  detailsTop: ComponentType<DetailsSlotProps>;
  detailsBottom: ComponentType<DetailsSlotProps>;
  tileBadge: ComponentType<ItemSlotProps>;
  tileFooter: ComponentType<ItemSlotProps>;
  empty: ComponentType<EmptySlotProps>;
  previewToolbar: ComponentType<PreviewSlotProps>;
  pickerFooter: ComponentType<PickerFooterSlotProps>;
  inputFooter: ComponentType<InputFooterSlotProps>;
}

export interface IconProps {
  /** A name from the icon set, such as `folder` or `image`, or a URL. */
  name: string;
  className?: string;
}

export interface ItemProps {
  item: BrowserItem;
  view: View;
  name: string;
  selected: boolean;
  disabled: boolean;
  dropping: boolean;
  /** The image for the item, or `null`. */
  thumbnail: string | null;
  /** Spread these on the root element. They make selection, keys, dragging, and ARIA work. */
  attributes: HTMLAttributes<HTMLDivElement> & { 'data-key': string };
  /** The rename field while the user renames the item, else `null`. */
  rename: ReactNode;
  /** The sync badge and the `tileBadge` slot. */
  badges: ReactNode;
  /** The `tileFooter` slot. */
  footer: ReactNode;
  onMore: (event: MouseEvent<HTMLButtonElement>) => void;
}

export interface Components {
  Icon: ComponentType<IconProps>;
  Tile: ComponentType<ItemProps>;
  Row: ComponentType<ItemProps>;
  Empty: ComponentType<EmptySlotProps>;
  Preview: ComponentType<{ entry: EntryData }>;
}

export interface Handlers {
  /** Uploads, links, remote files, and duplicates. */
  added: (entries: EntryData[]) => void;
  deleted: (items: { entries: EntryData[]; folders: FolderInfo[] }) => void;
  /** Renames and moves of entries. */
  updated: (entries: EntryData[]) => void;
  opened: (entry: EntryData) => void;
  selectionChanged: (entries: EntryData[], remote: RemoteItemData[]) => void;
  folderChanged: (path: string) => void;
  /** After a server action or a client action. `result` is `null` for client actions. */
  actionDone: (action: string, result: ActionResult | null, entries: EntryData[]) => void;
  error: (error: CabinetError) => void;
}

/** The props that `CabinetProvider` and each component take. The values of a component win. */
export interface Customization {
  actions?: ClientAction[];
  /** The names of actions to hide, including server actions. */
  hideActions?: string[];
  slots?: Partial<Slots>;
  components?: Partial<Components>;
  previews?: SourcePreviews;
  on?: Partial<Handlers>;
  labels?: Partial<Labels>;
}

export interface ResolvedCustomization {
  actions: ClientAction[];
  hideActions: string[];
  slots: Partial<Slots>;
  components: Partial<Components>;
  previews: SourcePreviews;
  on: Partial<Handlers>;
  labels: Labels;
}

const empty: ResolvedCustomization = {
  actions: [],
  hideActions: [],
  slots: {},
  components: {},
  previews: {},
  on: {},
  labels: defaultLabels,
};

const CustomizationContext = createContext<ResolvedCustomization>(empty);

/**
 * Objects merge by key. `actions` merge by name. `hideActions` add up. Where two values have the
 * same key or name, `over` wins.
 */
export function mergeCustomization(base: ResolvedCustomization, over: Customization): ResolvedCustomization {
  const names = new Set(over.actions?.map((action) => action.name));
  return {
    actions: [...base.actions.filter((action) => !names.has(action.name)), ...(over.actions ?? [])],
    hideActions: [...new Set([...base.hideActions, ...(over.hideActions ?? [])])],
    slots: { ...base.slots, ...over.slots },
    components: { ...base.components, ...over.components },
    previews: { ...base.previews, ...over.previews },
    on: { ...base.on, ...over.on },
    labels: { ...base.labels, ...over.labels },
  };
}

/** The customization of the nearest provider, with the component's own values on top. */
export function useCustomization({ actions, hideActions, slots, components, previews, on, labels }: Customization = {}): ResolvedCustomization {
  const base = useContext(CustomizationContext);
  return useMemo(
    () => mergeCustomization(base, { actions, hideActions, slots, components, previews, on, labels }),
    [base, actions, hideActions, slots, components, previews, on, labels],
  );
}

/** Gives the merged customization to the components inside, such as the browser in a picker. */
export function CustomizationScope({ value, children }: { value: ResolvedCustomization; children?: ReactNode }) {
  return <CustomizationContext.Provider value={value}>{children}</CustomizationContext.Provider>;
}

export function useLabels(): Labels {
  return useContext(CustomizationContext).labels;
}

export function useCustomComponents(): Partial<Components> {
  return useContext(CustomizationContext).components;
}
