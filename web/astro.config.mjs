import { defineConfig } from "astro/config";

export default defineConfig({
  output: "static",
  base: process.env.BASE_PATH ?? "/",
  publicDir: "./_public",
  outDir: "./_dist",
  build: {
    assets: "assets",
  },
});
