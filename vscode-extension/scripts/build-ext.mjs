import { execSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const flags = fileURLToPath(new URL("../src/build-flags.ts", import.meta.url));
const original = readFileSync(flags, "utf8");
const debug = process.argv.includes("--debug");

function run(script, args = "") {
	execSync(`npm run ${script}${args}`, {
		cwd: root,
		stdio: "inherit",
	});
}

try {
	writeFileSync(flags, `export const DEBUG_LOGS = ${debug};\n`);
	run("compile");
	run("package", debug ? " -- --out xboct-log-debug.vsix" : "");
} finally {
	writeFileSync(flags, original);
}
