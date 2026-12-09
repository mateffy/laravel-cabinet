import { createContext, type ReactNode, useContext, useMemo } from 'react';
import type { CabinetClient } from './client';
import { type Customization, CustomizationScope, type SourcePreviews, useCustomization } from './customize';

export type { SourcePreviews } from './customize';

export type Theme = 'light' | 'dark' | 'auto';

export interface CabinetContextValue {
  client: CabinetClient;
  previews: SourcePreviews;
  theme: Theme;
}

const CabinetContext = createContext<CabinetContextValue | null>(null);

export interface CabinetProviderProps extends Customization {
  client: CabinetClient;
  /** `auto` follows the system's dark mode. Default: `light`. */
  theme?: Theme;
  children?: ReactNode;
}

export function CabinetProvider({ client, theme = 'light', children, ...customization }: CabinetProviderProps) {
  const custom = useCustomization(customization);
  const value = useMemo(() => ({ client, previews: custom.previews, theme }), [client, custom.previews, theme]);
  return (
    <CabinetContext.Provider value={value}>
      <CustomizationScope value={custom}>{children}</CustomizationScope>
    </CabinetContext.Provider>
  );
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
