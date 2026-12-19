import { afterEach, beforeEach, expect, it, vi } from "vitest";

const env = vi.hoisted(() => ({
	execFile: vi.fn(),
	files: new Map<string, number>(),
	warnings: [] as string[],
	documents: [] as string[],
}));

vi.mock("node:child_process", () => ({ execFile: env.execFile }));

vi.mock("vscode", () => {
	class Uri {
		fsPath: string;

		constructor(fsPath: string) {
			this.fsPath = fsPath;
		}

		static joinPath(base: { fsPath: string }, ...parts: string[]): Uri {
			return new Uri([base.fsPath, ...parts].join("/"));
		}
	}
	return {
		Uri,
		FileType: { File: 1, Directory: 2 },
		workspace: {
			workspaceFolders: [] as unknown[],
			fs: {
				stat: vi.fn(async (uri: { fsPath: string }) => {
					const type = env.files.get(uri.fsPath);
					if (type === undefined) throw new Error("file is missing");
					return { type };
				}),
			},
		},
		window: {
			showWarningMessage: vi.fn((message: string) => {
				env.warnings.push(message);
			}),
			showTextDocument: vi.fn(async (uri: { fsPath: string }) => {
				env.documents.push(uri.fsPath);
			}),
		},
	};
});

import * as vscode from "vscode";
import { openRepoFile } from "./repo";

const SERVER = "http://127.0.0.1:45883";

function folder(name: string, path: string): vscode.WorkspaceFolder {
	return {
		name,
		index: 0,
		uri: { fsPath: path },
	} as unknown as vscode.WorkspaceFolder;
}

function setFolders(folders: vscode.WorkspaceFolder[]): void {
	(
		vscode.workspace as unknown as {
			workspaceFolders: vscode.WorkspaceFolder[];
		}
	).workspaceFolders = folders;
}

function jsonResponse(body: unknown, status = 200): Response {
	return new Response(JSON.stringify(body), {
		status,
		headers: { "content-type": "application/json" },
	});
}

const fetchMock = vi.fn<typeof fetch>();

beforeEach(() => {
	vi.stubGlobal("fetch", fetchMock);
	setFolders([]);
	env.files.clear();
	env.warnings.length = 0;
	env.documents.length = 0;
	env.execFile.mockReset();
	fetchMock.mockReset();
});

afterEach(() => {
	vi.unstubAllGlobals();
});

it("opens a file in the folder whose remote matches the server canonical key", async () => {
	const first = folder("first", "C:/work/first");
	const second = folder("second", "C:/work/second");
	setFolders([first, second]);
	env.files.set("C:/work/first/docs/notes.md", 1);
	env.execFile.mockImplementation(
		(
			_file: string,
			args: string[],
			_options: unknown,
			callback: (error: Error | null, stdout?: string) => void,
		) => {
			if (args[1] === "C:/work/first") {
				callback(null, "origin\tgit@GitHub.com:Acme/Repo.git (fetch)\n");
			} else {
				callback(
					null,
					"origin\thttps://github.com/other/project.git (fetch)\n",
				);
			}
		},
	);
	fetchMock.mockResolvedValueOnce(
		jsonResponse({
			keys: [
				"github.com/acme/repo",
				"github.com/acme/repo",
				"github.com/other/project",
			],
		}),
	);

	await openRepoFile(SERVER, "github.com/Acme/Repo", "docs/notes.md");

	expect(fetchMock).toHaveBeenCalledTimes(1);
	const [url, init] = fetchMock.mock.calls[0] ?? [];
	expect(url).toBe(`${SERVER}/api/repo_keys`);
	expect(init?.method).toBe("POST");
	expect(JSON.parse(String(init?.body))).toEqual({
		values: [
			"github.com/Acme/Repo",
			"git@GitHub.com:Acme/Repo.git",
			"https://github.com/other/project.git",
		],
	});
	expect(env.warnings).toEqual([]);
	expect(env.documents).toEqual(["C:/work/first/docs/notes.md"]);
});

it("rejects a relative path that points outside the repository before matching", async () => {
	setFolders([folder("first", "C:/work/first")]);
	env.files.set("C:/work/secret.md", 1);

	await openRepoFile(SERVER, "github.com/acme/repo", "../secret.md");

	expect(env.warnings).toEqual([
		"Xboct Log: ../secret.md points outside the repository",
	]);
	expect(env.execFile).not.toHaveBeenCalled();
	expect(fetchMock).not.toHaveBeenCalled();
	expect(env.documents).toEqual([]);
});

it("falls back to the only workspace folder when the server finds no match", async () => {
	const only = folder("only", "C:/work/only");
	setFolders([only]);
	env.files.set("C:/work/only/docs/notes.md", 1);
	env.execFile.mockImplementation(
		(
			_file: string,
			_args: string[],
			_options: unknown,
			callback: (error: Error | null, stdout?: string) => void,
		) =>
			callback(null, "origin\thttps://github.com/other/project.git (fetch)\n"),
	);
	fetchMock.mockResolvedValueOnce(
		jsonResponse({
			keys: ["github.com/acme/repo", "github.com/other/project"],
		}),
	);

	await openRepoFile(SERVER, "github.com/acme/repo", "docs/notes.md");

	expect(env.warnings).toEqual([]);
	expect(env.documents).toEqual(["C:/work/only/docs/notes.md"]);
});

it("falls back to the only workspace folder when the server is unreachable", async () => {
	const only = folder("only", "C:/work/only");
	setFolders([only]);
	env.files.set("C:/work/only/docs/notes.md", 1);
	env.execFile.mockImplementation(
		(
			_file: string,
			_args: string[],
			_options: unknown,
			callback: (error: Error | null, stdout?: string) => void,
		) => callback(null, "origin\thttps://github.com/acme/repo.git (fetch)\n"),
	);
	fetchMock.mockRejectedValueOnce(new TypeError("fetch failed"));

	await openRepoFile(SERVER, "github.com/acme/repo", "docs/notes.md");

	expect(env.warnings).toEqual([]);
	expect(env.documents).toEqual(["C:/work/only/docs/notes.md"]);
});

it("warns when several workspace folders exist and none match", async () => {
	setFolders([
		folder("first", "C:/work/first"),
		folder("second", "C:/work/second"),
	]);
	env.execFile.mockImplementation(
		(
			_file: string,
			_args: string[],
			_options: unknown,
			callback: (error: Error | null, stdout?: string) => void,
		) =>
			callback(null, "origin\thttps://github.com/other/project.git (fetch)\n"),
	);
	fetchMock.mockResolvedValueOnce(
		jsonResponse({
			keys: [
				"github.com/acme/repo",
				"github.com/other/project",
				"github.com/other/project",
			],
		}),
	);

	await openRepoFile(SERVER, "github.com/acme/repo", "docs/notes.md");

	expect(env.warnings).toEqual([
		"Xboct Log: no workspace folder matches github.com/acme/repo",
	]);
	expect(env.documents).toEqual([]);
});

it("warns when the selected workspace folder has no such file", async () => {
	setFolders([folder("only", "C:/work/only")]);
	env.execFile.mockImplementationOnce(
		(
			_file: string,
			_args: string[],
			_options: unknown,
			callback: (error: Error | null, stdout?: string) => void,
		) => callback(new Error("not a git repository")),
	);
	fetchMock.mockResolvedValueOnce(
		jsonResponse({ keys: ["github.com/acme/repo"] }),
	);

	await openRepoFile(SERVER, "github.com/acme/repo", "docs/missing.md");

	expect(env.warnings).toEqual([
		"Xboct Log: docs/missing.md is not a file in only",
	]);
	expect(env.documents).toEqual([]);
});
