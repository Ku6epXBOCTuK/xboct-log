import { execFile, spawn, type ChildProcess } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { debugLog } from "./debug-log";

const MAX_IMAGE_BYTES = 32 * 1024 * 1024;
const PNG_SIGNATURE = "89504e470d0a1a0a";
const CLIPBOARD_TIMEOUT_MS = 10_000;

interface ClipboardHelper {
	process: ChildProcess;
	buffer: string;
	pending: Array<(copied: boolean) => void>;
}

let clipboardHelper: ClipboardHelper | undefined;
let helperCommand: { name: string; args: string[] } | undefined;

export function configureClipboardHelper(extensionPath: string): void {
	const platform = `${process.platform}-${process.arch}`;
	const name =
		process.platform === "win32"
			? "xboct-log-clipboard.exe"
			: "xboct-log-clipboard";
	const path = join(extensionPath, "bin", platform, name);
	const found = existsSync(path);
	helperCommand = found ? { name: path, args: [] } : undefined;
	debugLog("configure", `${path} found=${found}`);
}

export async function copyImageToClipboard(png: string): Promise<boolean> {
	const data = Buffer.from(png, "base64");
	if (data.byteLength === 0 || data.byteLength > MAX_IMAGE_BYTES) {
		debugLog("copyImage", `rejected: size=${data.byteLength}`);
		return false;
	}
	if (data.subarray(0, 8).toString("hex") !== PNG_SIGNATURE) {
		debugLog("copyImage", "rejected: not a png");
		return false;
	}
	debugLog(
		"copyImage",
		`valid png, bytes=${data.byteLength}, platform=${process.platform}`,
	);
	if (process.platform === "win32" && (await copyWithHelper(data))) return true;
	return copyWithCommand(data);
}

async function copyWithCommand(data: Buffer): Promise<boolean> {
	debugLog("fallback", `enter, bytes=${data.byteLength}`);
	const folder = await mkdtemp(join(tmpdir(), "xboct-log-"));
	const file = join(folder, "image.png");
	try {
		await writeFile(file, data);
		await setClipboardImage(file);
		debugLog("fallback", "done");
		return true;
	} catch (error) {
		debugLog("fallback failed", String(error));
		console.warn("xboct-log: cannot copy the image", error);
		return false;
	} finally {
		await rm(folder, { recursive: true, force: true });
	}
}

export function ensureClipboardHelper(): ClipboardHelper | undefined {
	if (clipboardHelper !== undefined) return clipboardHelper;
	const command = helperCommand;
	if (command === undefined) return undefined;
	let child: ChildProcess;
	try {
		child = spawn(command.name, command.args, {
			windowsHide: true,
			stdio: ["pipe", "pipe", "ignore"],
		});
		debugLog("spawn", `${command.name} pid=${child.pid ?? "none"}`);
	} catch (error) {
		debugLog("spawn failed", String(error));
		console.warn("xboct-log: cannot start the clipboard helper", error);
		return undefined;
	}
	const helper: ClipboardHelper = { process: child, buffer: "", pending: [] };
	child.stdout?.setEncoding("utf8");
	child.stdout?.on("data", (chunk: string) => {
		helper.buffer += chunk;
		let end = helper.buffer.indexOf("\n");
		while (end !== -1) {
			const line = helper.buffer.slice(0, end).trim();
			helper.buffer = helper.buffer.slice(end + 1);
			debugLog("helper line", `${line} pending=${helper.pending.length}`);
			if (line !== "ready") helper.pending.shift()?.(line === "ok");
			end = helper.buffer.indexOf("\n");
		}
	});
	const reset = () => {
		if (clipboardHelper === helper) clipboardHelper = undefined;
		for (const settle of helper.pending.splice(0)) settle(false);
	};
	child.on("exit", reset);
	child.on("error", reset);
	child.stdin?.on("error", reset);
	clipboardHelper = helper;
	return helper;
}

export function stopClipboardHelper(): void {
	const helper = clipboardHelper;
	clipboardHelper = undefined;
	if (helper === undefined) return;
	for (const settle of helper.pending.splice(0)) settle(false);
	helper.process.kill();
}

function copyWithHelper(data: Buffer): Promise<boolean> {
	const helper = ensureClipboardHelper();
	if (helper === undefined) {
		debugLog("helper unavailable", "no helper command");
		return Promise.resolve(false);
	}
	return new Promise((resolve) => {
		const timer = setTimeout(() => {
			debugLog("helper timeout", `pending=${helper.pending.length}`);
			stopClipboardHelper();
			resolve(false);
		}, CLIPBOARD_TIMEOUT_MS);
		helper.pending.push((copied) => {
			clearTimeout(timer);
			debugLog("helper result", String(copied));
			resolve(copied);
		});
		debugLog("helper stdin", `bytes=${data.byteLength}`);
		const header = Buffer.alloc(4);
		header.writeUInt32BE(data.byteLength);
		helper.process.stdin?.write(header);
		helper.process.stdin?.write(data);
	});
}

function setClipboardImage(file: string): Promise<void> {
	const command = clipboardCommand(file);
	if (command === undefined) {
		return Promise.reject(new Error("the platform is not supported"));
	}
	return new Promise((resolve, reject) => {
		execFile(
			command.name,
			command.args,
			{ timeout: 15_000, windowsHide: true },
			(error) => {
				if (error) reject(error);
				else resolve();
			},
		);
	});
}

function clipboardCommand(
	file: string,
): { name: string; args: string[] } | undefined {
	if (process.platform === "win32") {
		const path = file.replace(/'/g, "''");
		const script = [
			"Add-Type -AssemblyName System.Windows.Forms",
			"Add-Type -AssemblyName System.Drawing",
			`$image=[System.Drawing.Image]::FromFile('${path}')`,
			"[System.Windows.Forms.Clipboard]::SetImage($image)",
			"$image.Dispose()",
		].join("; ");
		return {
			name: "powershell.exe",
			args: ["-Sta", "-NoProfile", "-NonInteractive", "-Command", script],
		};
	}
	if (process.platform === "darwin") {
		return {
			name: "osascript",
			args: [
				"-e",
				`set the clipboard to (read (POSIX file "${file}") as «class PNGf»)`,
			],
		};
	}
	return {
		name: "sh",
		args: [
			"-c",
			'command -v wl-copy >/dev/null && wl-copy --type image/png < "$1" || xclip -selection clipboard -t image/png -i "$1"',
			"sh",
			file,
		],
	};
}
