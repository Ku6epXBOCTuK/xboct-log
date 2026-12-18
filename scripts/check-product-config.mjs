import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import {
	readProductConfig,
	renderInstallerDefines,
} from "./product-config/generate.mjs";

const root = fileURLToPath(new URL("..", import.meta.url)).replace(
	/[\\/]$/,
	"",
);
const problems = [];

function read(rel) {
	return readFileSync(join(root, rel), "utf8");
}

function expect(condition, message) {
	if (!condition) problems.push(message);
}

function expectIncludes(rel, value, label = value) {
	expect(read(rel).includes(value), `${rel}: missing ${label}`);
}

function expectExcludes(rel, value, label = value) {
	expect(!read(rel).includes(value), `${rel}: stale ${label}`);
}

const config = readProductConfig();
for (const [key, type] of [
	["host", "string"],
	["devPort", "number"],
	["vitePort", "number"],
	["productPort", "number"],
	["productUrl", "string"],
	["productDataDirName", "string"],
]) {
	expect(
		typeof config[key] === type,
		`product.config.json: ${key} must be ${type}`,
	);
}

expect(
	config.productUrl === `http://${config.host}:${config.productPort}`,
	"product.config.json: productUrl must match host and productPort",
);

const generatedIssPath = "installer/product.config.generated.iss";
if (existsSync(join(root, generatedIssPath))) {
	expect(
		read(generatedIssPath) === renderInstallerDefines(config),
		`${generatedIssPath}: out of sync with product.config.json`,
	);
}

const extensionPackage = JSON.parse(read("vscode-extension/package.json"));
expect(
	extensionPackage.contributes?.configuration?.properties?.[
		"xboctLog.serverUrl"
	]?.default === config.productUrl,
	"vscode-extension/package.json: xboctLog.serverUrl.default must match productUrl",
);

expectIncludes("scripts/dev.mjs", "product.config.json");
expectExcludes("scripts/dev.mjs", '"45883"');
expectExcludes("scripts/dev.mjs", '"5173"');

expectIncludes("vite.config.ts", "product.config.json");
expectExcludes("vite.config.ts", '"45883"');

expectIncludes("scripts/e2e/ui-server.mjs", "product.config.json");
expectExcludes("scripts/e2e/ui-server.mjs", "?? 5173");

expectIncludes("scripts/package.mjs", "product.config.json");
expectIncludes("scripts/package.mjs", "product-config");
expectIncludes("scripts/package.mjs", "generate.mjs");
expectExcludes("scripts/package.mjs", "--port 45881");
expectExcludes("scripts/package.mjs", "port 45881");

expectIncludes(
	"installer/xboct-log.iss",
	'#include "product.config.generated.iss"',
);
expectExcludes("installer/xboct-log.iss", "--port 45881");

expectIncludes("vscode-extension/scripts/build.mjs", "product.config.json");
expectExcludes("vscode-extension/src/config.ts", '"http://127.0.0.1:45881"');
expectExcludes("vscode-extension/src/config.ts", '|| "45881"');
expectExcludes("vscode-extension/src/config.ts", 'return "45881"');

expectIncludes("README.md", String(config.productPort));
expectIncludes("README.md", String(config.devPort));
expectIncludes("README.md", String(config.vitePort));
expectIncludes("AGENTS.md", `127.0.0.1:${config.devPort}`);

if (problems.length > 0) {
	console.error("product config check failed:");
	for (const problem of problems) console.error(`- ${problem}`);
	process.exit(1);
}
