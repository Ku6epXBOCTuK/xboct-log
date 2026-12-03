import { readdir, readFile } from "node:fs/promises";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const src = join(root, "src");

const manifestPath = join(
	root,
	"node_modules/@ku6epxboctuk/ui-kit/src/manifest.ts",
);
const manifestText = await readFile(manifestPath, "utf8");
const manifestCode = manifestText
	.replace(/\/\/ NOTE:[^\n]*\n/, "")
	.replace(/export const publicParts =/, "const publicParts =")
	.replace(/as const;?/, ";")
	.replace(/\nexport type[\s\S]*/, "");
const publicParts = new Function(`${manifestCode}\nreturn publicParts;`)();

const declared = new Set(
	Object.values(publicParts).flatMap((group) => group.parts),
);
const pinned = new Set(
	JSON.parse(await readFile(join(src, "styles/ui-kit-parts.json"), "utf8")),
);

async function svelteFiles(dir) {
	const entries = await readdir(dir, { withFileTypes: true });
	const files = [];
	for (const entry of entries) {
		const path = join(dir, entry.name);
		if (entry.isDirectory()) {
			files.push(...(await svelteFiles(path)));
		} else if (entry.name.endsWith(".svelte")) {
			files.push(path);
		}
	}
	return files;
}

const failures = [];
const used = new Set();
for (const file of await svelteFiles(src)) {
	const text = await readFile(file, "utf8");
	const lines = text.split(/\r?\n/);
	for (const [index, line] of lines.entries()) {
		if (line.includes(":global(.ui-")) {
			failures.push(
				`LOCAL CONTRACT VIOLATION: ${relative(root, file)}:${index + 1} uses :global(.ui-*). Move the rule to src/styles/ui-kit-overrides.css and key it by data-ui, data-part or a state attribute.`,
			);
		}
		if (
			line.includes(":global(") &&
			(line.includes("[data-ui") || line.includes("[data-part"))
		) {
			failures.push(
				`LOCAL CONTRACT VIOLATION: ${relative(root, file)}:${index + 1} styles kit DOM via :global([data-ui/data-part]). Move the rule to src/styles/ui-kit-overrides.css.`,
			);
		}
	}
	for (const match of text.matchAll(/data-part\s*=\s*"([^"]+)"/g)) {
		used.add(match[1]);
	}
}

const overrides = await readFile(
	join(src, "styles/ui-kit-overrides.css"),
	"utf8",
);
for (const [index, line] of overrides.split(/\r?\n/).entries()) {
	if (/\.ui-[a-z]/.test(line)) {
		failures.push(
			`LOCAL CONTRACT VIOLATION: src/styles/ui-kit-overrides.css:${index + 1} keys by .ui-* class. Use data-ui, data-part or a state attribute instead.`,
		);
	}
}
for (const match of overrides.matchAll(/data-part\s*=\s*"([^"]+)"/g)) {
	used.add(match[1]);
}

for (const part of used) {
	if (declared.has(part)) continue;
	if (pinned.has(part)) {
		failures.push(
			`UIKIT CONTRACT REGRESSION: data-part="${part}" is used by the app and pinned in src/styles/ui-kit-parts.json, but @ku6epxboctuk/ui-kit/manifest no longer declares it.\nACTION: create a task in the XBOCT-log tracker, project ui-kit (UIKIT), and fix the kit. Do not add a local :global override, class alias or pinned CSS patch.`,
		);
	} else {
		failures.push(
			`LOCAL CONTRACT VIOLATION: data-part="${part}" is not declared by @ku6epxboctuk/ui-kit/manifest and is not pinned. Check the spelling or get a published part from ui-kit.`,
		);
	}
}

if (failures.length > 0) {
	console.error(failures.join("\n\n"));
	process.exitCode = 1;
} else {
	console.log(`ui-kit contract: ${used.size} parts used, all declared`);
}
