import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative } from "node:path";

const root = process.cwd();
const kitTokens = join(
	root,
	"node_modules",
	"@ku6epxboctuk",
	"ui-kit",
	"tokens",
);

function tokenNames(...files) {
	const names = new Set();
	for (const file of files) {
		const css = readFileSync(join(kitTokens, file), "utf8");
		for (const match of css.matchAll(/--ui-[a-z0-9-]+(?=\s*:)/g)) {
			names.add(match[0]);
		}
	}
	return names;
}

function walk(dir) {
	const out = [];
	for (const entry of readdirSync(dir)) {
		const full = join(dir, entry);
		if (statSync(full).isDirectory()) out.push(...walk(full));
		else if (/\.(svelte|css|ts)$/.test(entry)) out.push(full);
	}
	return out;
}

const known = tokenNames("tool.css", "kawaii.css");
const files = walk(join(root, "src"));
const problems = [];
let references = 0;

const appCssText = readFileSync(join(root, "src", "app.css"), "utf8");
const appTokens = new Set(
	[...appCssText.matchAll(/^\s*(--app-[a-z0-9-]+)\s*:/gm)].map(
		(match) => match[1],
	),
);

for (const file of files) {
	const text = readFileSync(file, "utf8");
	const rel = relative(root, file).replaceAll("\\", "/");
	const isAppCss = rel === "src/app.css";

	for (const match of text.matchAll(/--[a-z0-9-]+\s*:/g)) {
		const name = match[0].slice(0, -1).trim();
		if (name.startsWith("--_")) continue;
		if (isAppCss) {
			if (name.startsWith("--app-")) continue;
			if (name.startsWith("--ui-") && known.has(name)) continue;
			problems.push(`${rel}: invalid token definition ${name}`);
			continue;
		}
		problems.push(
			`${rel}: defines ${name}, only local --_* properties are allowed outside src/app.css`,
		);
	}

	for (const match of text.matchAll(/var\(\s*(--[a-z0-9-]+)/g)) {
		const name = match[1];
		references += 1;
		if (name.startsWith("--_")) continue;
		if (name.startsWith("--app-")) {
			if (!appTokens.has(name))
				problems.push(`${rel}: unknown app token ${name}`);
			continue;
		}
		if (name.startsWith("--ui-")) {
			if (!known.has(name)) problems.push(`${rel}: unknown token ${name}`);
			continue;
		}
		problems.push(
			`${rel}: legacy token ${name}, use --ui-*, --app-* or local --_*`,
		);
	}
}

if (problems.length > 0) {
	console.error(problems.join("\n"));
	console.error(`\nToken check failed: ${problems.length} problem(s).`);
	process.exit(1);
}

console.log(
	`Token check: ${known.size} kit tokens, ${appTokens.size} app tokens, ${references} references resolved.`,
);
