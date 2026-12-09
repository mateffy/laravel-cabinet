import { type ComponentType, createContext, type ReactNode, useContext, useMemo } from 'react';
import type { CabinetClient } from './client';
import type { EntryData } from './types';

export type Theme = 'light' | 'dark' | 'auto';

/** Previews for entries of a source, by source name, such as `youtube`. */
export type SourcePreviews = Record<string, ComponentType<{ entry: EntryData }>>;

export interface CabinetContextValue {
  client: CabinetClient;
  previews: SourcePreviews;
  theme: Theme;
}

const CabinetContext = createContext<CabinetContextValue | null>(null);

export interface CabinetProviderProps {
  client: CabinetClient;
  previews?: SourcePreviews;
  /** `auto` follows the system's dark mode. Default: `light`. */
  theme?: Theme;
  children?: ReactNode;
}

export function CabinetProvider({ client, previews, theme = 'light', children }: CabinetProviderProps) {
  const value = useMemo(() => ({ client, previews: previews ?? {}, theme }), [client, previews, theme]);
  return <CabinetContext.Provider value={value}>{children}</CabinetContext.Provider>;
}

export function useCabinet(): CabinetContextValue {
  const value = useContext(CabinetContext);
  if (!value) {
    throw new Error('useCabinet() needs a <CabinetProvider> above it.');
  }
  return value;
}

/** For components that also work without a provider, such as `FilePreview`. */
export function useOptionalCabinet(): CabinetContextValue | null {
  return useContext(CabinetContext);
}
