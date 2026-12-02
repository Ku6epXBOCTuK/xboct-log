import { existsSync, statSync } from "node:fs";
import { join } from "node:path";
import { backupSeed, newestSeed } from "./e2e/lib/seed.mjs";

const root = join(import.meta.dirname, "..", ".dev");
const seedDir = join(root, "seed");
const target = process.env.XBOCT_LOG_DEV_DB ?? join(root, "xboct-log.db");

function fail(message) {
	console.error(message);
	process.exit(1);
}

if (!existsSync(seedDir)) {
	fail(`seed directory not found: ${seedDir}`);
}

const source = newestSeed();
if (!source) {
	fail(`no .db snapshots in ${seedDir}`);
}

const stat = statSync(source);

await backupSeed(source, target);

console.log(`seeded ${source} -> ${target}`);
console.log(`snapshot mtime: ${new Date(stat.mtimeMs).toISOString()}`);
console.log(`snapshot size:  ${stat.size} bytes`);
console.log(
	"restart the dev server: a running server keeps its own file handle and keeps showing the old data",
);
