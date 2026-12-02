import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const repo = fileURLToPath(new URL("../..", import.meta.url));
const args = process.argv.slice(2);
const debug = args.includes("--debug");
const outIndex = args.indexOf("--out");

if (outIndex !== -1 && !args[outIndex + 1]) {
	throw new Error("--out needs a path");
}

const version = JSON.parse(
	readFileSync(join(root, "package.json"), "utf8"),
).version;
const fallback = debug ? "xboct-log-debug.vsix" : `xboct-log-${version}.vsix`;
const out =
	outIndex === -1 ? join(root, fallback) : resolve(repo, args[outIndex + 1]);
mkdirSync(dirname(out), { recursive: true });

execFileSync(
	process.execPath,
	[join(root, "scripts", "build.mjs"), ...(debug ? ["--debug"] : [])],
	{
		cwd: root,
		stdio: "inherit",
	},
);
execFileSync(
	process.execPath,
	[
		join(root, "node_modules", "@vscode", "vsce", "vsce"),
		"package",
		"--no-dependencies",
		"--out",
		out,
	],
	{
		cwd: root,
		stdio: "inherit",
	},
);
