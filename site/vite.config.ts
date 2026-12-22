import { resolve } from "node:path";

import { defineConfig } from "vite";

// GitHub Pages가 저장소 이름 아래(rhseung.github.io/vault/)에 올린다.
export default defineConfig({
  base: "/vault/",
  build: {
    outDir: "dist",
    rollupOptions: { input: { share: resolve(import.meta.dirname, "s/index.html") } },
  },
});
