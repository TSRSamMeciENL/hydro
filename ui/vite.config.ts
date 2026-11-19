import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// In dev, the daemon runs on its default address and Vite proxies the API to it.
export default defineConfig({
  plugins: [svelte()],
  server: {
    proxy: {
      "/api": { target: "http://127.0.0.1:7420", ws: true },
    },
  },
});
