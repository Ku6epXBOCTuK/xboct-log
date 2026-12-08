import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const root = process.cwd();
const dirs = [
	join(root, "crates/core/docs/tools"),
	join(root, "crates/server/docs"),
];
const failed = [];

const files = dirs.flatMap((dir) =>
	readdirSync(dir, { recursive: true })
		.filter((entry) => typeof entry === "string" && entry.endsWith(".md"))
		.map((entry) => join(dir, entry)),
);

const operations = [
	...readFileSync(
		join(root, "crates/core/src/common/op_name.rs"),
		"utf8",
	).matchAll(/^\s+\w+ => "([a-z0-9_]+)",/gm),
].map((match) => match[1]);
const documented = new Set(
	files
		.filter((file) => file.replaceAll("\\", "/").includes("/core/docs/tools/"))
		.map((file) => file.split(/[\\/]/).pop().replace(/\.md$/, "")),
);
for (const name of operations) {
	if (!documented.has(name))
		failed.push(`crates/core/docs/tools/${name}.md: missing`);
}
for (const name of documented) {
	if (!operations.includes(name))
		failed.push(`crates/core/docs/tools/${name}.md: no operation`);
}

for (const file of files) {
	const text = readFileSync(file, "utf8");
	const relative = file.slice(root.length + 1).replaceAll("\\", "/");
	if ([...text].some((character) => character.codePointAt(0) > 127)) {
		failed.push(`${relative}: non-ASCII text`);
	}
	for (const [index, line] of text.split("\n").entries()) {
		if (line.length > 120) {
			failed.push(`${relative}:${index + 1}: line is ${line.length} chars`);
		}
	}
}

for (const message of failed) console.error(message);
if (failed.length > 0) process.exit(1);
console.log(`tool docs: ${files.length} files`);
