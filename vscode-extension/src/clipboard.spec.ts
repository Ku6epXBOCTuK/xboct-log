import { EventEmitter } from "node:events";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const helper = vi.hoisted(() => ({
	writes: [] as string[],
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
	stdin = { write: (chunk: string) => helper.writes.push(chunk) };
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

it("sends the png to the helper and resolves on ok", async () => {
	const child = new FakeChild();
	helper.spawn.mockReturnValue(child);

	const copied = copyImageToClipboard(PNG);

	expect(helper.spawn).toHaveBeenCalledWith(
		join(
			extensionPath,
			"bin",
			`win32-${process.arch}`,
			"xboct-log-clipboard.exe",
		),
		[],
		{ windowsHide: true, stdio: ["pipe", "pipe", "ignore"] },
	);
	expect(helper.writes).toEqual([`${PNG}\n`]);
	child.stdout.emit("data", "ok\n");
	await expect(copied).resolves.toBe(true);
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
