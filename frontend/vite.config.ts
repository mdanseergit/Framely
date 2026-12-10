import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import path from "path";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  optimizeDeps: {
    include: ["throughput", "abslink", "abslink/w3c", "lfa-ponyfill", "rvfc-polyfill"],
    exclude: ["jassub"],
  },
  worker: {
    format: "es",
  },
  resolve: {
    alias: { "@": path.resolve(__dirname, "./src") },
  },
  server: {
    port: 5173,
    strictPort: true,
    proxy: {
      "/api": "http://localhost:8000",
      "/tasks": "http://localhost:8000",
      "/media": "http://localhost:8000",
      "/health": "http://localhost:8000",
      "/healthz": "http://localhost:8000",
      "/readyz": "http://localhost:8000",
      "/studio": "http://localhost:8000",
      "/youtube": "http://localhost:8000",
      "/mcp": "http://localhost:8000",
      "/open": "http://localhost:8000",
      "/oauth": "http://localhost:8000",
      "/.well-known": "http://localhost:8000",
      "/install-plugin": "http://localhost:8000",
      "/llms.txt": "http://localhost:8000",
      "/agent-manifest.json": "http://localhost:8000",
    },
  },
  // Tauri expects the dev server to be available quickly; disable HMR overlay clash
  clearScreen: false,
  envPrefix: ["VITE_"],
});
