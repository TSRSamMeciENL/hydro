import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// In dev, the daemon runs on its default address and Vite proxies the API to it.
export default defineConfig({
  plugins: [svelte()],
  build: {
    rolldownOptions: {
      output: {
        // xterm changes rarely: its own chunk stays cached across UI updates.
        codeSplitting: {
          groups: [{ name: "xterm", test: /node_modules[\\/]@xterm[\\/]xterm/ }],
        },
      },
    },
    // Shiki ships one chunk per language grammar, downloaded only when a file in that language is opened; a few
    // (C++, Emacs Lisp) are ~800 kB on their own. The chunks loaded at startup stay far below this.
    chunkSizeWarningLimit: 900,
  },
  server: {
    proxy: {
      "/api": { target: "http://127.0.0.1:7420", ws: true },
    },
  },
});
