import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import {
	existsSync,
	mkdtempSync,
	readdirSync,
	readFileSync,
	rmSync,
	statSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, relative, resolve, sep } from "node:path";
import { run } from "./package-runner.mjs";

function argument(name) {
	const index = process.argv.indexOf(name);
	const value = index === -1 ? undefined : process.argv[index + 1];
	if (!value) throw new Error(`${name} is required`);
	return value;
}

function walk(dir, base = dir) {
	const files = [];
	for (const entry of readdirSync(dir, { withFileTypes: true })) {
		const full = join(dir, entry.name);
		if (entry.isDirectory()) {
			files.push(...walk(full, base));
		} else if (entry.isFile()) {
			files.push(relative(base, full).split(sep).join("/"));
		}
	}
	return files.sort();
}

function checkStatic(binary) {
	const result = spawnSync("readelf", ["-l", binary], { encoding: "utf8" });
	if (result.error) {
		throw new Error(
			`readelf is required to verify the static binary: ${result.error.message}`,
		);
	}
	if (result.status !== 0) {
		throw new Error(`readelf failed: ${result.stderr}`);
	}
	if (/^\s*INTERP\s/m.test(result.stdout)) {
		throw new Error(`${binary} is dynamically linked`);
	}
}

async function waitForHealth(url, version, child, output) {
	const deadline = Date.now() + 30_000;
	while (Date.now() < deadline) {
		if (child.exitCode !== null) {
			throw new Error(
				`server exited early with ${child.exitCode}: ${output()}`,
			);
		}
		try {
			const response = await fetch(`${url}api/health`, {
				signal: AbortSignal.timeout(1000),
			});
			if (response.ok) {
				const body = await response.json();
				if (
					body.ok === true &&
					body.app === "xboct-log" &&
					body.version === version
				) {
					return;
				}
			}
		} catch {
			// NOTE: the server is still starting
		}
		await new Promise((resolve) => setTimeout(resolve, 250));
	}
	throw new Error(`health check did not report ${version}: ${output()}`);
}

async function stop(child) {
	if (child.exitCode !== null) return;
	const exited = once(child, "exit");
	if (process.platform === "win32") {
		spawnSync("taskkill", ["/pid", String(child.pid), "/t", "/f"], {
			stdio: "ignore",
		});
	} else {
		child.kill("SIGTERM");
	}
	const timer = setTimeout(() => {
		if (child.exitCode === null) child.kill("SIGKILL");
	}, 10000);
	await exited;
	clearTimeout(timer);
}

async function main() {
	const archive = resolve(argument("--archive"));
	const target = argument("--target");
	const version = argument("--version");
	const stageName = `xboct-log-${version}-${target}`;
	const root = mkdtempSync(join(tmpdir(), "xboct-log-smoke-"));
	const data = join(root, "data");
	let child;
	try {
		run("tar", ["-xf", archive, "-C", root], root);
		const app = join(root, stageName);
		if (!existsSync(app))
			throw new Error(`archive does not contain ${stageName}`);
		const binary = join(
			app,
			target === "win-x64" ? "xboct-log.exe" : "xboct-log",
		);
		if (!existsSync(binary)) throw new Error(`binary is missing: ${binary}`);
		if (target === "linux-x64") checkStatic(binary);

		const before = walk(app);
		let stdout = "";
		let stderr = "";
		child = spawn(
			binary,
			["--port", "0", "--host", "127.0.0.1", "--data", data, "--no-open"],
			{
				cwd: root,
				env: { ...process.env, XBOCT_LOG_BACKUP_DISABLED: "1" },
				stdio: ["ignore", "pipe", "pipe"],
			},
		);
		child.stdout.on("data", (chunk) => {
			stdout += chunk;
		});
		child.stderr.on("data", (chunk) => {
			stderr += chunk;
		});
		const output = () => `stdout: ${stdout}\nstderr: ${stderr}`;

		const instanceFile = join(data, "instance.json");
		let instance;
		const deadline = Date.now() + 30000;
		while (!instance && Date.now() < deadline) {
			if (child.exitCode !== null) {
				throw new Error(`server exited early: ${output()}`);
			}
			try {
				instance = JSON.parse(readFileSync(instanceFile, "utf8"));
			} catch {
				await new Promise((resolve) => setTimeout(resolve, 100));
			}
		}
		if (!instance) throw new Error("instance.json was not written");
		await waitForHealth(instance.url, version, child, output);

		const page = await fetch(instance.url);
		if (page.status !== 200 || !(await page.text()).includes("<html")) {
			throw new Error(`SPA shell was not served: ${page.status}`);
		}
		const after = walk(app);
		if (before.join("\n") !== after.join("\n")) {
			throw new Error("the server wrote files into the application directory");
		}
		for (const file of [
			"xboct-log.db",
			"auth.db",
			"mcp-sessions.db",
			join("logs", "xboct-log.log"),
		]) {
			if (!statSync(join(data, file)).isFile()) {
				throw new Error(`data file is missing: ${file}`);
			}
		}
		const fileLog = readFileSync(join(data, "logs", "xboct-log.log"), "utf8");
		if (!fileLog.includes("listening on")) {
			throw new Error("log file does not contain the startup line");
		}
		if (!`${stdout}\n${stderr}`.includes("listening on")) {
			throw new Error(
				`console output does not contain the startup line: ${output()}`,
			);
		}
		await stop(child);
		child = undefined;
		console.log(`smoke passed: ${stageName}`);
	} finally {
		if (child) await stop(child);
		rmSync(root, { recursive: true, force: true });
	}
}

await main();
