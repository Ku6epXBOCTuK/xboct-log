import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../..", import.meta.url)).replace(
	/[\\/]$/,
	"",
);
const configPath = join(root, "product.config.json");
const outputPath = join(root, "installer", "product.config.generated.iss");

export function readProductConfig() {
	return JSON.parse(readFileSync(configPath, "utf8"));
}

export function renderInstallerDefines(config) {
	return [
		`#define ProductHost "${config.host}"`,
		`#define ProductPort "${config.productPort}"`,
		`#define ProductUrl "${config.productUrl}"`,
		`#define ProductDataDirName "${config.productDataDirName}"`,
		'#define ProductLaunchArgs "--port {#ProductPort} --data ""{localappdata}\\{#ProductDataDirName}"""',
		"",
	].join("\n");
}

if (
	process.argv[1] &&
	resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url))
) {
	const config = readProductConfig();
	mkdirSync(dirname(outputPath), { recursive: true });
	writeFileSync(outputPath, renderInstallerDefines(config));
}
