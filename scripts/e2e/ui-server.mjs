import { mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import {
	ensureBinary,
	startServer,
	stopServer,
	waitForHealth,
} from "./lib/mcp.mjs";

const ROOT = join(import.meta.dirname, "..", "..");
const E2E = join(ROOT, ".dev", "e2e");
const productConfig = JSON.parse(
	readFileSync(join(ROOT, "product.config.json"), "utf8"),
);
const PORT = Number(process.env.E2E_PORT ?? productConfig.vitePort);

mkdirSync(E2E, { recursive: true });
ensureBinary();

const server = startServer({ port: PORT });

let closing = false;
function close() {
	if (closing) {
		return;
	}
	closing = true;
	void stopServer(server, { keep: true });
}

process.on("SIGINT", () => {
	close();
	process.exit(0);
});
process.on("SIGTERM", () => {
	close();
	process.exit(0);
});
process.on("exit", close);

await waitForHealth(server.base);
console.log(`[e2e] ui on ${server.base}`);
