import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { McpClient, valueOf } from "./e2e/lib/mcp.mjs";
import { formatProfile, fromShape } from "./seed/profile.mjs";

const args = process.argv.slice(2);
const argument = (name) => {
	const index = args.indexOf(name);
	return index === -1 ? undefined : args[index + 1];
};

const shapePath = argument("--shape");
const url = argument("--url");
const out =
	argument("--out") ?? join(import.meta.dirname, "seed", "profile.json");

if ((shapePath === undefined) === (url === undefined)) {
	console.error("pass either --shape <file|-> or --url <base>");
	process.exit(1);
}

async function readShape() {
	if (shapePath !== undefined) {
		const text =
			shapePath === "-"
				? readFileSync(0, "utf8")
				: readFileSync(shapePath, "utf8");
		return JSON.parse(text);
	}
	const client = new McpClient(url.replace(/\/$/, ""));
	await client.initialize();
	return valueOf(await client.callTool("data_shape", {}));
}

try {
	const profile = fromShape(await readShape());
	writeFileSync(out, formatProfile(profile));
	console.log(`profile written to ${out}`);
} catch (error) {
	console.error(`cannot build a profile: ${error.message}`);
	process.exit(1);
}
