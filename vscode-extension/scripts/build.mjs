import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { context } from "esbuild";

const root = fileURLToPath(new URL("..", import.meta.url));
const debug = process.argv.includes("--debug");
const watch = process.argv.includes("--watch");
const productConfig = JSON.parse(
	readFileSync(join(root, "..", "product.config.json"), "utf8"),
);

execFileSync(
	process.execPath,
	[
		join(root, "node_modules", "typescript", "bin", "tsc"),
		"-p",
		".",
		"--noEmit",
	],
	{
		cwd: root,
		stdio: "inherit",
	},
);

const src = join(root, "src");
const entryPoints = readdirSync(src)
	.filter(
		(name) =>
			name.endsWith(".ts") &&
			!name.endsWith(".spec.ts") &&
			!name.endsWith(".d.ts"),
	)
	.map((name) => join(src, name));

const outdir = join(root, "out");
rmSync(outdir, { recursive: true, force: true });

const ctx = await context({
	absWorkingDir: root,
	entryPoints,
	outdir,
	format: "cjs",
	platform: "node",
	target: "es2022",
	sourcemap: true,
	define: {
		__DEBUG_LOGS__: JSON.stringify(debug),
		__PRODUCT_DEFAULT_SERVER_URL__: JSON.stringify(productConfig.productUrl),
	},
});

if (watch) {
	await ctx.watch();
} else {
	await ctx.rebuild();
	await ctx.dispose();
}
