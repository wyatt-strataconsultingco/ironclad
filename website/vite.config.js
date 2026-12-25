import { defineConfig } from "vite";
import { resolve } from "node:path";

export default defineConfig({
  root: ".",
  publicDir: "public",
  build: {
    outDir: "dist",
    emptyOutDir: true,
    rollupOptions: {
      input: {
        main: resolve(__dirname, "index.html"),
        whitepaper: resolve(__dirname, "whitepaper.html"),
        node: resolve(__dirname, "node.html"),
        wallet: resolve(__dirname, "wallet.html"),
        roadmap: resolve(__dirname, "roadmap.html"),
        faq: resolve(__dirname, "faq.html"),
      },
    },
  },
});
