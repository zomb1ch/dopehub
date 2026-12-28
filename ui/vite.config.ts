import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { viteSingleFile } from "vite-plugin-singlefile";

// The complete UI is compiled into one self-contained HTML file which is
// embedded into the Rust executable. No assets are fetched at runtime.
export default defineConfig({
  plugins: [react(), viteSingleFile()],
  build: {
    outDir: fileURLToPath(new URL("../hub/resources", import.meta.url)),
    emptyOutDir: true,
    target: "es2022",
    cssCodeSplit: false,
    assetsInlineLimit: 100_000_000,
    chunkSizeWarningLimit: 5000,
  },
});
