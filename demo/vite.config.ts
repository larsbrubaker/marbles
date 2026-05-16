import { defineConfig } from "vite";
import { resolve } from "node:path";

// GitHub Pages serves the demo at https://larsbrubaker.github.io/marbles/
// so all asset paths must be prefixed accordingly. Local `vite dev` is fine
// with a relative base too.
export default defineConfig({
  base: "./",
  build: {
    rollupOptions: {
      input: {
        main: resolve(__dirname, "index.html"),
        phone: resolve(__dirname, "phone.html"),
      },
    },
  },
});
