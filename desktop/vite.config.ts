import { defineConfig } from "vite";
import { createHash } from "node:crypto";
import { realpathSync } from "node:fs";
import { fileURLToPath } from "node:url";

const identity = createHash("sha256").update(realpathSync(fileURLToPath(new URL(".", import.meta.url)))).digest("hex");

export default defineConfig({
  base: "./",
  plugins: [{
    name: "ugee-dev-owner",
    configureServer(server) {
      server.middlewares.use("/__ugee_dev_owner", (_req, res) => {
        res.setHeader("Content-Type", "text/plain");
        res.setHeader("Cache-Control", "no-store");
        res.end(identity);
      });
    }
  }],
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"]
    }
  }
});
