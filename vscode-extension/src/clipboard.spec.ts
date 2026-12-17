import { EventEmitter } from "node:events";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const helper = vi.hoisted(() => ({
	writes: [] as Array<string | Buffer>,
	spawn: vi.fn(),
	execFile: vi.fn(
		(
			_file: string,
			_args: string[],
			_options: unknown,
			callback: (error: Error | null) => void,
		) => callback(new Error("the fallback is not part of this test")),
	),
}));

vi.mock("node:child_process", () => ({
	execFile: helper.execFile,
	spawn: helper.spawn,
}));

import {
	configureClipboardHelper,
	copyImageToClipboard,
	stopClipboardHelper,
} from "./clipboard";

const PNG =
	"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

class FakeChild extends EventEmitter {
	stdin = Object.assign(new EventEmitter(), {
		write: (chunk: string | Buffer) => {
			helper.writes.push(chunk);
			return true;
		},
	});
	stdout = Object.assign(new EventEmitter(), { setEncoding: vi.fn() });
	kill = vi.fn();
}

const originalPlatform = process.platform;
vi.spyOn(console, "warn").mockImplementation(() => {});
let extensionPath: string;

beforeEach(() => {
	Object.defineProperty(process, "platform", {
		value: "win32",
		configurable: true,
	});
	extensionPath = mkdtempSync(join(tmpdir(), "xboct-clipboard-test-"));
	const helperDir = join(extensionPath, "bin", `win32-${process.arch}`);
	mkdirSync(helperDir, { recursive: true });
	writeFileSync(join(helperDir, "xboct-log-clipboard.exe"), "");
	configureClipboardHelper(extensionPath);
	helper.writes.length = 0;
	helper.spawn.mockClear();
});

afterEach(() => {
	stopClipboardHelper();
	rmSync(extensionPath, { recursive: true, force: true });
	Object.defineProperty(process, "platform", {
		value: originalPlatform,
		configurable: true,
	});
});

it("resolves false when the helper reports an error", async () => {
	const child = new FakeChild();
	helper.spawn.mockReturnValue(child);

	const copied = copyImageToClipboard(PNG);
	child.stdout.emit("data", "err clipboard is busy\n");

	await expect(copied).resolves.toBe(false);
});

it("rejects a non-png payload before starting the helper", async () => {
	await expect(copyImageToClipboard("bm90IGEgcG5n")).resolves.toBe(false);
	expect(helper.spawn).not.toHaveBeenCalled();
});

it("sends the png as a length-prefixed binary frame", async () => {
	const child = new FakeChild();
	helper.spawn.mockReturnValue(child);

	const copied = copyImageToClipboard(PNG);
	const [header, payload] = helper.writes;
	if (!Buffer.isBuffer(header) || !Buffer.isBuffer(payload)) {
		throw new Error("the helper must receive two buffers");
	}
	expect(header.readUInt32BE(0)).toBe(payload.byteLength);
	expect(payload.equals(Buffer.from(PNG, "base64"))).toBe(true);
	child.stdout.emit("data", "ok\n");
	await expect(copied).resolves.toBe(true);
});

it("resolves false when the helper stdin fails", async () => {
	const child = new FakeChild();
	helper.spawn.mockReturnValue(child);

	const copied = copyImageToClipboard(PNG);
	child.stdin.emit("error", new Error("the pipe is closed"));
	await expect(copied).resolves.toBe(false);
});
