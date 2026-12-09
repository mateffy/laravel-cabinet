import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [react()],
  build: {
    lib: {
      entry: 'src/index.ts',
      formats: ['es'],
      fileName: 'index',
    },
    rollupOptions: {
      external: ['react', 'react-dom', 'react/jsx-runtime'],
    },
  },
  test: {
    environment: 'jsdom',
    // The end-to-end test builds and starts the Rust app, so the machine is busy while the rest runs.
    testTimeout: 15_000,
    coverage: {
      include: ['src/**/*.{ts,tsx}'],
    },
  },
});
