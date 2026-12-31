import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';

// Fixed output filenames let src/server.rs embed the built assets with include_str!
// without a hashed filename changing on every build.
export default defineConfig({
  plugins: [vue()],
  base: '/',
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    cssCodeSplit: false,
    chunkSizeWarningLimit: 1200,
    rollupOptions: {
      output: {
        // Single-file bundle: src/server.rs embeds exactly app.js and app.css,
        // so dynamic chunks must never be emitted.
        inlineDynamicImports: true,
        entryFileNames: 'assets/app.js',
        chunkFileNames: 'assets/app-[name].js',
        assetFileNames: (assetInfo) =>
          assetInfo.name && assetInfo.name.endsWith('.css')
            ? 'assets/app.css'
            : 'assets/[name][extname]',
      },
    },
  },
});
