import { paraglideVitePlugin } from "@inlang/paraglide-js";
import babel from "@rolldown/plugin-babel";
import tailwindcss from "@tailwindcss/vite";
import { tanstackRouter } from "@tanstack/router-plugin/vite";
import react, { reactCompilerPreset } from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [
    // The messages of `messages/en.json`, compiled as the dev server, the build and the tests start, and again as they
    // change. `paraglide-js compile`, first in `package.json`'s scripts, writes them to disk for `tsc` and the linters.
    paraglideVitePlugin({ project: "./project.inlang" }),
    // Before React's plugin, as the router's asks. `tsr.config.json` says where the routes and their tree are. Each
    // route's components load with their page, but in the tests, whose pages would each wait for their chunk.
    tanstackRouter({ target: "react", autoCodeSplitting: process.env.VITEST === undefined }),
    tailwindcss(),
    react(),
    babel({ presets: [reactCompilerPreset()] }),
  ],
  // `.vite/manifest.json` names the files Vite hashed, which the server's `.page(..)` keeps a year.
  build: { manifest: true },
  server: {
    proxy: {
      // The server's `url` in the workspace's Cargo.toml, `[[workspace.metadata.quoll.server]]`, and the `listen` of
      // `dev.toml`: the three change together.
      "/api": "http://127.0.0.1:4171",
    },
  },
});
