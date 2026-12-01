import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vite";

// Serves the real frontend with a fake backend for Playwright.
export default defineConfig({
  root: new URL("./mock", import.meta.url).pathname,
  plugins: [vue()],
  clearScreen: false,
  server: { port: 1430, strictPort: true },
});
