import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const root = process.cwd();
const toolsDir = join(root, "crates/core/docs/tools");
const rulesDir = join(root, "crates/core/docs/rules");
const dirs = [toolsDir, rulesDir, join(root, "crates/server/docs")];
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
		.filter((file) => file.startsWith(toolsDir))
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

const rules = new Set(
	files
		.filter((file) => file.startsWith(rulesDir))
		.map((file) => file.split(/[\\/]/).pop().replace(/\.md$/, "")),
);

const used = new Map();

function record(rule, name) {
	if (!used.has(rule)) used.set(rule, new Set());
	used.get(rule).add(name);
}

const rawPhrases = [
	["'PREFIX-NUMBER' form", ["projects_update.md"]],
	["Active tags list", ["tags_list.md", "instructions.md"]],
	["plan_names ({id, name})", []],
	["succeeded, failed", []],
	["fenced block", []],
	["Create a new record even when", []],
	["provenance only", []],
];

for (const file of files) {
	const text = readFileSync(file, "utf8");
	const relative = file.slice(root.length + 1).replaceAll("\\", "/");
	const name = file.split(/[\\/]/).pop();
	if ([...text].some((character) => character.codePointAt(0) > 127)) {
		failed.push(`${relative}: non-ASCII text`);
	}
	for (const [index, line] of text.split("\n").entries()) {
		if (line.length > 120) {
			failed.push(`${relative}:${index + 1}: line is ${line.length} chars`);
		}
	}
	for (const match of text.matchAll(/\{\{rule:([a-z0-9-]+)\}\}/g)) {
		record(match[1], name);
		if (!rules.has(match[1]))
			failed.push(`${relative}: unknown rule ${match[1]}`);
	}
	for (const match of text.matchAll(/\{\{(?!rule:[a-z0-9-]+\}\})/g)) {
		failed.push(`${relative}: stray placeholder ${match[0]}`);
	}
	if (!file.startsWith(rulesDir)) {
		for (const [phrase, allowed] of rawPhrases) {
			if (!allowed.includes(name) && text.includes(phrase))
				failed.push(`${relative}: duplicated rule phrase ${phrase}`);
		}
	}
}

const rust = [];
for (const dir of ["crates/core/src", "crates/ops/src", "crates/server/src"]) {
	for (const entry of readdirSync(join(root, dir), { recursive: true })) {
		if (typeof entry === "string" && entry.endsWith(".rs"))
			rust.push({
				name: entry.split(/[\\/]/).pop(),
				text: readFileSync(join(root, dir, entry), "utf8"),
			});
	}
}

const rustText = rust.map((file) => file.text).join("\n");
for (const rule of rules) {
	const path = `docs/rules/${rule}.md`;
	for (const file of rust) {
		if (file.text.includes(path)) record(rule, file.name);
	}
	if (!used.has(rule) && !rustText.includes(path))
		failed.push(`crates/core/docs/rules/${rule}.md: unused rule`);
}

for (const message of failed) console.error(message);
if (failed.length > 0) process.exit(1);
console.log(`tool docs: ${files.length} files, ${rules.size} rules`);
for (const rule of [...rules].sort()) {
	console.log(`  ${rule}: ${[...used.get(rule)].sort().join(", ")}`);
}
