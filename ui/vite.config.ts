import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1430, strictPort: true },
  build: { outDir: "dist", emptyOutDir: true },
  test: { environment: "happy-dom" },
} as never);
