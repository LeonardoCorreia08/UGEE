// Tauri beforeDevCommand: use one Vite server per project, never kill another process.
import { createServer } from "vite";
import { createHash } from "node:crypto";
import { realpathSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { createConnection } from "node:net";
const root = realpathSync(fileURLToPath(new URL("../", import.meta.url)));
const identity = createHash("sha256").update(root).digest("hex");
const host = "127.0.0.1", port = 1420;
const endpoint = `http://${host}:${port}/__ugee_dev_owner`;
async function portInUse() {
  return new Promise(resolve => {
    const socket = createConnection({host, port});
    socket.setTimeout(1000);
    const done = result => { socket.destroy(); resolve(result); };
    socket.once("connect", () => done(true));
    socket.once("error", () => done(false));
    socket.once("timeout", () => done(true));
  });
}
if (await portInUse()) {
  try {
    const response = await fetch(endpoint, {signal: AbortSignal.timeout(1500), redirect:"error"});
    if (response.ok && (await response.text()) === identity) {
      console.log("[UGEE] Reutilizando o servidor Vite deste projeto na porta 1420.");
      process.exit(0);
    }
  } catch { /* An occupied port is not proof of ownership. */ }
  console.error("[UGEE] Porta 1420 ocupada por outro servidor ou por uma versão antiga do UGEE. Feche o terminal Vite anterior (Ctrl+C) e execute AUGEE.bat novamente. Nenhum processo foi encerrado.");
  process.exit(1);
}
let server;
try {
  // Programmatic Vite has no CLI command-lock; strictPort still prevents collisions.
  server = await createServer({root, server:{host,port,strictPort:true}, clearScreen:false});
  await server.listen();
  server.printUrls();
  const close = async () => { await server.close(); process.exit(0); };
  process.once("SIGINT", close);
  process.once("SIGTERM", close);
} catch (error) {
  console.error("[UGEE] Não foi possível iniciar o servidor:", error.message);
  await server?.close();
  process.exitCode = 1;
}
