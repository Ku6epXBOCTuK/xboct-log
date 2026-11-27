import { appendFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DEBUG_LOGS } from "./build-flags";

const LOG_PATH = join(tmpdir(), "xboct-log-clipboard-debug.log");
let failed = false;

export function debugLog(event: string, detail = ""): void {
	if (!DEBUG_LOGS || failed) return;
	try {
		appendFileSync(
			LOG_PATH,
			`${new Date().toISOString()} ${event} ${detail}\n`,
		);
	} catch {
		failed = true;
	}
}
