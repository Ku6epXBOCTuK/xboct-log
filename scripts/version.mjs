import { appendFileSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const ROOT = fileURLToPath(new URL("..", import.meta.url)).replace(
	/[\\/]$/,
	"",
);

function jsonVersion(path) {
	const data = JSON.parse(readFileSync(path, "utf8"));
	if (typeof data.version !== "string") {
		throw new Error(`${path}: version is missing`);
	}
	return data.version;
}

export function workspaceVersion(root = ROOT) {
	const packageVersion = jsonVersion(join(root, "package.json"));
	const cargo = readFileSync(join(root, "Cargo.toml"), "utf8");
	const match = cargo.match(/^version = "([^"]+)"$/m);
	if (!match) throw new Error("Cargo.toml: workspace version is missing");
	return {
		package: packageVersion,
		extension: jsonVersion(join(root, "vscode-extension", "package.json")),
		cargo: match[1],
	};
}

export function validateReleaseVersion(raw, root = ROOT) {
	const version = String(raw ?? "")
		.trim()
		.replace(/^v/, "");
	if (!/^\d+\.\d+\.\d+$/.test(version)) {
		throw new Error(`version must look like 1.2.3, got '${raw ?? ""}'`);
	}
	const versions = workspaceVersion(root);
	for (const [label, value] of [
		["package.json", versions.package],
		["vscode-extension/package.json", versions.extension],
		["Cargo.toml", versions.cargo],
	]) {
		if (value !== version) {
			throw new Error(`${label} has ${value}, expected ${version}`);
		}
	}
	return version;
}

if (
	process.argv[1] &&
	resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url))
) {
	const version = validateReleaseVersion(process.argv[2]);
	if (process.env.GITHUB_OUTPUT) {
		appendFileSync(process.env.GITHUB_OUTPUT, `version=${version}\n`);
	}
	console.log(version);
}
