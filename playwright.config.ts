import { defineConfig } from "@playwright/test";

// Tauri renders with WebKitGTK on Linux, so WebKit is the browser that matters.
export default defineConfig({
  testDir: "e2e",
  fullyParallel: true,
  workers: 2,
  reporter: [["list"]],
  use: { baseURL: "http://localhost:1430", viewport: { width: 1040, height: 720 } },
  projects: [{ name: "webkit", use: { browserName: "webkit" } }],
  webServer: {
    command: "vite --config e2e/vite.config.ts",
    url: "http://localhost:1430",
    reuseExistingServer: true,
  },
});
