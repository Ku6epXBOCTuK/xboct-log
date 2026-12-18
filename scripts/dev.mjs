import { execFileSync, spawn, spawnSync } from "node:child_process";
import { cpSync, mkdirSync, readFileSync, rmSync } from "node:fs";
import { join, resolve, sep } from "node:path";

const root = resolve(import.meta.dirname, "..");
const productConfig = JSON.parse(
	readFileSync(join(root, "product.config.json"), "utf8"),
);
const port = process.env.XBOCT_LOG_DEV_PORT ?? String(productConfig.devPort);
const vitePort = String(productConfig.vitePort);
const dataDir = resolve(process.env.XBOCT_LOG_DEV_DATA ?? join(root, ".dev"));
const base = `http://${productConfig.host}:${port}`;

function fail(message) {
	console.error(message);
	process.exit(1);
}

function debugDir() {
	const metadata = JSON.parse(
		execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], {
			cwd: root,
			encoding: "utf8",
		}),
	);
	return join(metadata.target_directory, "debug");
}

function stageWeb() {
	console.log("[dev] building the spa");
	const built = spawnSync("pnpm", ["build:spa"], {
		cwd: root,
		stdio: "inherit",
		shell: true,
	});
	if (built.status !== 0) {
		fail("pnpm build:spa failed");
	}
	const web = join(debugDir(), "web");
	mkdirSync(debugDir(), { recursive: true });
	rmSync(web, { recursive: true, force: true });
	cpSync(join(root, "build"), web, { recursive: true });
	console.log(`[dev] staged web in ${web}`);
}

if (dataDir !== root && !dataDir.startsWith(root + sep)) {
	fail(
		`the dev data folder must stay inside the repository (${root}), got ${dataDir}; clear XBOCT_LOG_DEV_DATA to use .dev`,
	);
}
mkdirSync(dataDir, { recursive: true });
stageWeb();

const env = {
	...process.env,
	XBOCT_LOG_DEV_PORT: port,
	XBOCT_LOG_HOST: "127.0.0.1",
	XBOCT_LOG_BACKUP_DISABLED: "1",
};

function expectedInstanceId() {
	const path = join(dataDir, "instance.id");
	let id;
	try {
		id = readFileSync(path, "utf8").trim();
	} catch {
		fail(`cannot read ${path}; start the server once to create it`);
	}
	if (!id) fail(`${path} is empty`);
	return id;
}

async function inspect() {
	try {
		const response = await fetch(`${base}/api/health`, {
			signal: AbortSignal.timeout(1000),
		});
		if (!response.ok) return null;
		return await response.json();
	} catch {
		return null;
	}
}

function killTree(child) {
	if (child === undefined || child.exitCode !== null) return;
	if (process.platform === "win32") {
		spawn("taskkill", ["/pid", String(child.pid), "/t", "/f"], {
			stdio: "ignore",
			shell: true,
		});
		return;
	}
	child.kill();
}

let rust;
const running = await inspect();
if (running) {
	const expected = expectedInstanceId();
	if (running.instanceId !== expected) {
		fail(
			`port ${port} belongs to another instance with the instance id ${running.instanceId ?? "unknown"}; the dev instance expects ${expected}; stop it or run with another XBOCT_LOG_DEV_PORT`,
		);
	}
	console.log(`rust server already running at ${base}`);
} else {
	console.log(`starting rust server at ${base} with ${dataDir}`);
	rust = spawn(
		"cargo",
		[
			"run",
			"-p",
			"xboct-log-cli",
			"--",
			"--port",
			port,
			"--host",
			"127.0.0.1",
			"--data",
			dataDir,
			"--no-open",
		],
		{ cwd: root, stdio: "inherit", env },
	);

	const deadline = Date.now() + 10 * 60_000;
	while (!(await inspect())) {
		if (rust.exitCode !== null) {
			console.error("rust server exited before becoming healthy");
			process.exit(rust.exitCode ?? 1);
		}
		if (Date.now() > deadline) {
			console.error("rust server did not become healthy in 10 minutes");
			killTree(rust);
			process.exit(1);
		}
		await new Promise((resolve) => setTimeout(resolve, 500));
	}
	console.log(`rust server ready at ${base}`);
}

const vite = spawn(
	"pnpm",
	["exec", "vite", "dev", "--port", vitePort, "--host", productConfig.host],
	{
		cwd: root,
		stdio: "inherit",
		env,
		shell: true,
	},
);

function shutdown() {
	killTree(vite);
	killTree(rust);
	process.exit(0);
}

process.on("SIGINT", shutdown);
process.on("SIGTERM", shutdown);

vite.on("exit", (code) => {
	killTree(rust);
	process.exit(code ?? 0);
});
