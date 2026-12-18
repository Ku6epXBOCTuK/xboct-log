import { execFileSync, spawnSync } from "node:child_process";
import {
	chmodSync,
	copyFileSync,
	cpSync,
	existsSync,
	mkdirSync,
	readFileSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { run } from "./package-runner.mjs";
import { ROOT, validateReleaseVersion, workspaceVersion } from "./version.mjs";

const TARGETS = {
	"win-x64": {
		triple: "x86_64-pc-windows-msvc",
		binary: "xboct-log.exe",
		os: "windows",
	},
	"linux-x64": {
		triple: "x86_64-unknown-linux-musl",
		binary: "xboct-log",
		os: "linux",
	},
};

const DEPLOY_FILES = [
	"xboct-log.service",
	"xboct-log.env.example",
	"Caddyfile.example",
	"nginx.conf.example",
];

function parseArgs(argv) {
	const options = {
		target: undefined,
		version: undefined,
		skipBuild: false,
		installer: false,
		noArchive: false,
	};
	for (let index = 0; index < argv.length; index += 1) {
		const arg = argv[index];
		if (arg === "--skip-build") options.skipBuild = true;
		else if (arg === "--installer") options.installer = true;
		else if (arg === "--no-archive") options.noArchive = true;
		else if (arg === "--target" || arg === "--version") {
			const value = argv[index + 1];
			if (!value) throw new Error(`${arg} needs a value`);
			index += 1;
			if (arg === "--target") options.target = value;
			else options.version = value;
		} else {
			throw new Error(`unknown argument: ${arg}`);
		}
	}
	options.target ??=
		process.platform === "win32"
			? "win-x64"
			: process.platform === "linux"
				? "linux-x64"
				: undefined;
	return options;
}

function targetDirectory() {
	const metadata = JSON.parse(
		execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], {
			cwd: ROOT,
			encoding: "utf8",
		}),
	);
	return metadata.target_directory;
}

function checkWeb(version) {
	const web = join(ROOT, "build");
	for (const file of ["index.html", "xboct-log-web.json"]) {
		if (!existsSync(join(web, file))) {
			throw new Error(`build/${file} is missing; run pnpm build`);
		}
	}
	const manifest = JSON.parse(
		readFileSync(join(web, "xboct-log-web.json"), "utf8"),
	);
	if (manifest.app !== "xboct-log" || manifest.version !== version) {
		throw new Error(
			`build/xboct-log-web.json does not match xboct-log ${version}; run pnpm build`,
		);
	}
	return web;
}

function stageWindows(stage, logicalName, productConfig) {
	const portable = [
		"@echo off",
		"setlocal",
		`"%~dp0${logicalName}" --data "%~dp0data" --port ${productConfig.productPort} %*`,
	].join("\r\n");
	writeFileSync(
		join(stage, "xboct-log-portable.cmd"),
		`${portable}\r\n`,
		"ascii",
	);
	const readme = [
		"Xboct Log",
		"",
		"Start: double-click xboct-log-portable.cmd",
		"Your data stays in the data folder next to this file.",
		`The app listens on port ${productConfig.productPort}; pass another port as the first argument if it is taken.`,
		"",
		"Backups, media and the database live in the data folder, and are kept when the app is updated.",
	].join("\r\n");
	writeFileSync(join(stage, "README.txt"), `${readme}\r\n`, "utf8");
}

function stageLinux(stage) {
	copyFileSync(join(ROOT, "deploy", "install.sh"), join(stage, "install.sh"));
	chmodSync(join(stage, "install.sh"), 0o755);
	copyFileSync(join(ROOT, "deploy", "README.md"), join(stage, "README.md"));
	const deploy = join(stage, "deploy");
	mkdirSync(deploy, { recursive: true });
	for (const file of DEPLOY_FILES) {
		copyFileSync(join(ROOT, "deploy", file), join(deploy, file));
	}
}

function archive(target, stageRoot, stageName, name, dist) {
	const output = join(dist, name);
	rmSync(output, { force: true });
	if (target.os === "windows") {
		run("tar", ["-a", "-c", "-f", output, "-C", stageRoot, stageName], ROOT);
	} else {
		run("tar", ["-czf", output, "-C", stageRoot, stageName], ROOT);
	}
	return output;
}

const options = parseArgs(process.argv.slice(2));
const targetName = options.target;
if (!targetName || !(targetName in TARGETS)) {
	throw new Error(
		`--target must be one of: ${Object.keys(TARGETS).join(", ")}`,
	);
}
const target = TARGETS[targetName];
if (target.os === "windows" && process.platform !== "win32") {
	throw new Error("win-x64 packaging must run on Windows");
}
if (target.os === "linux" && process.platform !== "linux") {
	throw new Error("linux-x64 packaging must run on Linux");
}
const version = validateReleaseVersion(
	options.version ?? workspaceVersion().package,
);
const productConfig = JSON.parse(
	readFileSync(join(ROOT, "product.config.json"), "utf8"),
);
run(
	process.execPath,
	[join(ROOT, "scripts", "product-config", "generate.mjs")],
	ROOT,
);

if (!options.skipBuild) {
	run("pnpm", ["build"], ROOT);
	run(
		"cargo",
		[
			"build",
			"--release",
			"--locked",
			"-p",
			"xboct-log-cli",
			"--target",
			target.triple,
		],
		ROOT,
	);
}

const web = checkWeb(version);
const binary = join(targetDirectory(), target.triple, "release", target.binary);
if (!existsSync(binary)) {
	throw new Error(`the rust binary is missing: ${binary}`);
}

const stageRoot = join(ROOT, ".dev", "package");
const stageName = `xboct-log-${version}-${targetName}`;
const stage = join(stageRoot, stageName);
const dist = join(ROOT, "dist");
rmSync(stage, { recursive: true, force: true });
mkdirSync(stage, { recursive: true });
mkdirSync(dist, { recursive: true });

copyFileSync(binary, join(stage, target.binary));
if (target.os === "linux") chmodSync(join(stage, target.binary), 0o755);
cpSync(web, join(stage, "web"), { recursive: true });

if (target.os === "windows") {
	stageWindows(stage, target.binary, productConfig);
} else {
	stageLinux(stage);
}

if (!options.noArchive) {
	const suffix = target.os === "windows" ? "zip" : "tar.gz";
	const name = `xboct-log-${version}-${targetName}.${suffix}`;
	const file = archive(target, stageRoot, stageName, name, dist);
	console.log(`archive: ${file}`);
}

if (target.os === "linux") {
	const installer = join(dist, "install-linux.sh");
	copyFileSync(join(ROOT, "deploy", "install.sh"), installer);
	chmodSync(installer, 0o755);
	console.log(`installer: ${installer}`);
}

if (options.installer) {
	if (target.os !== "windows") {
		throw new Error("--installer is supported only for win-x64");
	}
	const iscc = spawnSync("iscc", [], { stdio: "ignore" });
	if (iscc.error) {
		throw new Error(
			"iscc not found. Install Inno Setup 6 and rerun with --installer.",
		);
	}
	run(
		"iscc",
		[
			`/DAppVersion=${version}`,
			`/DStageDir=${stage}`,
			`/DOutputDir=${dist}`,
			join(ROOT, "installer", "xboct-log.iss"),
		],
		ROOT,
	);
	console.log(`installer: ${dist}`);
}
