import { execFile } from "node:child_process";
import * as vscode from "vscode";

const GIT_TIMEOUT_MS = 3000;
const REPO_KEYS_TIMEOUT_MS = 3000;

function gitRemotes(folder: vscode.WorkspaceFolder): Promise<string[]> {
	return new Promise((resolve) => {
		execFile(
			"git",
			["-C", folder.uri.fsPath, "remote", "-v"],
			{ timeout: GIT_TIMEOUT_MS, windowsHide: true },
			(error, stdout) => {
				if (error) {
					resolve([]);
					return;
				}
				const remotes = stdout
					.split(/\r?\n/)
					.map((line) => line.trim().split(/\s+/)[1] ?? "")
					.filter((value) => value !== "");
				resolve(remotes);
			},
		);
	});
}

async function repoKeys(
	serverUrl: string,
	values: string[],
): Promise<Array<string | null> | null> {
	let response: Response;
	try {
		response = await fetch(`${serverUrl}/api/repo_keys`, {
			method: "POST",
			headers: { "content-type": "application/json" },
			body: JSON.stringify({ values }),
			signal: AbortSignal.timeout(REPO_KEYS_TIMEOUT_MS),
		});
	} catch {
		return null;
	}
	if (!response.ok) return null;

	let body: unknown;
	try {
		body = await response.json();
	} catch {
		return null;
	}
	if (typeof body !== "object" || body === null) return null;
	const keys = (body as { keys?: unknown }).keys;
	if (!Array.isArray(keys) || keys.length !== values.length) return null;
	if (!keys.every((key) => key === null || typeof key === "string"))
		return null;
	return keys as Array<string | null>;
}

async function repoFolder(
	serverUrl: string | undefined,
	repo: string,
): Promise<vscode.WorkspaceFolder | undefined> {
	const folders = vscode.workspace.workspaceFolders ?? [];
	if (folders.length === 0) return undefined;
	const fallback = folders.length === 1 ? folders[0] : undefined;
	if (serverUrl === undefined) return fallback;

	const remotesByFolder = await Promise.all(folders.map(gitRemotes));
	const remotes = remotesByFolder.flat();
	const keys = await repoKeys(serverUrl, [repo, ...remotes]);
	if (keys === null) return fallback;
	const wanted = keys[0];
	if (wanted === null) return fallback;

	let offset = 1;
	for (let index = 0; index < folders.length; index++) {
		const count = remotesByFolder[index].length;
		for (let remote = 0; remote < count; remote++) {
			if (keys[offset + remote] === wanted) return folders[index];
		}
		offset += count;
	}
	return fallback;
}

function relativeSegments(path: string): string[] | null {
	const segments = path
		.split("/")
		.filter((part) => part !== "" && part !== ".");
	if (segments.length === 0) return null;
	if (
		segments.some(
			(part) => part === ".." || part.includes("\\") || part.includes(":"),
		)
	) {
		return null;
	}
	return segments;
}

export async function openRepoFile(
	serverUrl: string | undefined,
	repo: string,
	path: string,
): Promise<void> {
	if (path === "") return;
	const segments = relativeSegments(path);
	if (segments === null) {
		void vscode.window.showWarningMessage(
			`Xboct Log: ${path} points outside the repository`,
		);
		return;
	}
	const folder = await repoFolder(serverUrl, repo);
	if (folder === undefined) {
		void vscode.window.showWarningMessage(
			`Xboct Log: no workspace folder matches ${repo === "" ? "the link" : repo}`,
		);
		return;
	}
	const uri = vscode.Uri.joinPath(folder.uri, ...segments);
	let type: vscode.FileType | undefined;
	try {
		type = (await vscode.workspace.fs.stat(uri)).type;
	} catch {
		type = undefined;
	}
	if (type === undefined || (type & vscode.FileType.File) === 0) {
		void vscode.window.showWarningMessage(
			`Xboct Log: ${path} is not a file in ${folder.name}`,
		);
		return;
	}
	await vscode.window.showTextDocument(uri, { preview: true });
}
