import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const build = join(root, "build");

if (!existsSync(join(build, "index.html"))) {
	console.error("build/index.html is missing; run vite build first");
	process.exit(1);
}

const { version } = JSON.parse(
	readFileSync(join(root, "package.json"), "utf8"),
);
const manifest = { app: "xboct-log", version };
writeFileSync(
	join(build, "xboct-log-web.json"),
	`${JSON.stringify(manifest, null, "\t")}\n`,
);
console.log(`[web] wrote build/xboct-log-web.json for ${version}`);
