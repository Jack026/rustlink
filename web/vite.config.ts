import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// Relative base './' ensures CSS, JS, and assets resolve cleanly on both
// GitHub Pages project subpaths (https://jack026.github.io/rustlink/) and local previews.
export default defineConfig({
  base: './',
  plugins: [react()],
  build: {
    outDir: 'dist',
    sourcemap: false,
    chunkSizeWarningLimit: 1200,
    rollupOptions: {
      output: {
        manualChunks: {
          motion: ['framer-motion'],
          three: ['three', '@react-three/fiber', '@react-three/drei'],
        },
      },
    },
  },
});
