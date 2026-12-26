// The page's build. The site serves it from /play/marbles/, so every path is relative.
import { defineConfig } from 'vite';

export default defineConfig({
  base: './',
  // Goes on the pkg files' addresses (src/main.js).
  define: { __BUILD_ID__: JSON.stringify(Date.now().toString(36)) },
  // main.js awaits at its top level.
  build: { target: 'es2022' },
});
