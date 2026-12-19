import { randomBytes } from "node:crypto";
import * as vscode from "vscode";
import { copyImageToClipboard } from "./clipboard";
import {
	currentTheme,
	serverTarget,
	type ValidServerTarget,
	VIEW_TYPE,
} from "./config";
import { debugLog } from "./debug-log";
import { startGateway, type StartedGateway } from "./gateway";
import { checkHealth } from "./health";
import { openRepoFile } from "./repo";
import type { SecretStorage } from "./session";

let current: vscode.WebviewPanel | undefined;
let renderRequest = 0;

interface ActiveBoard {
	panel: vscode.WebviewPanel;
	serverUrl: string;
	gateway: StartedGateway;
}

let activeBoard: ActiveBoard | undefined;
let gatewayWork: Promise<unknown> = Promise.resolve();

function enqueue<T>(task: () => Promise<T>): Promise<T> {
	const result = gatewayWork.then(task, task);
	gatewayWork = result.then(
		() => undefined,
		() => undefined,
	);
	return result;
}

function ensureGateway(
	panel: vscode.WebviewPanel,
	serverUrl: string,
	secrets: SecretStorage,
): Promise<ActiveBoard | undefined> {
	return enqueue(async () => {
		if (current !== panel) return undefined;
		if (activeBoard?.panel === panel && activeBoard.serverUrl === serverUrl) {
			return activeBoard;
		}
		const previous = activeBoard;
		activeBoard = undefined;
		if (previous !== undefined) await previous.gateway.close();
		if (current !== panel) return undefined;
		const gateway = await startGateway({ serverUrl, secrets });
		if (current !== panel) {
			await gateway.close();
			return undefined;
		}
		activeBoard = { panel, serverUrl, gateway };
		return activeBoard;
	});
}

function shutdownGateway(panel?: vscode.WebviewPanel): Promise<void> {
	return enqueue(async () => {
		if (
			panel !== undefined &&
			activeBoard !== undefined &&
			activeBoard.panel !== panel
		) {
			return;
		}
		const previous = activeBoard;
		activeBoard = undefined;
		if (previous !== undefined) await previous.gateway.close();
	});
}

export function activateView(
	context: vscode.ExtensionContext,
): vscode.Disposable {
	const serializer = vscode.window.registerWebviewPanelSerializer(VIEW_TYPE, {
		deserializeWebviewPanel: async (panel) => {
			attach(panel, context);
			await render(panel, context);
		},
	});
	const configuration = vscode.workspace.onDidChangeConfiguration((event) => {
		if (
			current !== undefined &&
			event.affectsConfiguration(`${VIEW_TYPE}.serverUrl`)
		) {
			void render(current, context);
		}
	});
	return vscode.Disposable.from(serializer, configuration);
}

export async function closeView(): Promise<void> {
	current = undefined;
	renderRequest++;
	await shutdownGateway();
}

export function reloadBoard(): void {
	void current?.webview.postMessage({ type: "xboct-log:reload" });
}

export function notifyTheme(): void {
	void current?.webview.postMessage({
		type: "xboct-log:theme",
		theme: currentTheme(),
	});
}

export async function openBoard(
	context: vscode.ExtensionContext,
): Promise<void> {
	if (current) {
		current.reveal(vscode.ViewColumn.One);
		return;
	}

	const panel = vscode.window.createWebviewPanel(
		VIEW_TYPE,
		"Xboct Log",
		vscode.ViewColumn.One,
		{ enableScripts: true, retainContextWhenHidden: true },
	);

	attach(panel, context);
	await render(panel, context);
}

function attach(
	panel: vscode.WebviewPanel,
	context: vscode.ExtensionContext,
): void {
	panel.webview.options = { enableScripts: true };

	const messages = panel.webview.onDidReceiveMessage((message) => {
		if (isMessage(message, "xboct-log:retry")) void render(panel, context);
		if (isMessage(message, "xboct-log:settings")) {
			void vscode.commands.executeCommand(
				"workbench.action.openSettings",
				"xboctLog",
			);
		}
		if (isMessage(message, "xboct-log:open-browser")) {
			const target = serverTarget();
			if (target.kind === "valid") {
				void vscode.env.openExternal(vscode.Uri.parse(target.url));
			}
		}
		if (isMessage(message, "xboct-log:next-tab")) {
			void vscode.commands.executeCommand(
				"workbench.action.openNextRecentlyUsedEditorInGroup",
			);
		}
		if (isMessage(message, "xboct-log:prev-tab")) {
			void vscode.commands.executeCommand(
				"workbench.action.openPreviousRecentlyUsedEditorInGroup",
			);
		}
		if (isMessage(message, "xboct-log:open-media")) {
			const target = serverTarget();
			const url = (message as { url?: unknown }).url;
			if (
				target.kind === "valid" &&
				typeof url === "string" &&
				isServerUrl(url, target)
			) {
				void vscode.env.openExternal(vscode.Uri.parse(url));
			}
		}
		if (isMessage(message, "xboct-log:open-external")) {
			const url = (message as { url?: unknown }).url;
			if (typeof url === "string" && isExternalUrl(url)) {
				void vscode.env.openExternal(vscode.Uri.parse(url));
			}
		}
		if (isMessage(message, "xboct-log:open-file")) {
			const { repo, path } = message as { repo?: unknown; path?: unknown };
			const target = serverTarget();
			void openRepoFile(
				target.kind === "valid" ? target.url : undefined,
				typeof repo === "string" ? repo : "",
				typeof path === "string" ? path : "",
			);
		}
		if (isMessage(message, "xboct-log:copy-image")) {
			const { requestId, png } = message as {
				requestId?: unknown;
				png?: unknown;
			};
			debugLog(
				"webview copy-image",
				`requestId=${typeof requestId === "string" ? requestId : "none"} png=${
					typeof png === "string" ? png.length : "none"
				}`,
			);
			if (typeof requestId === "string" && typeof png === "string") {
				void copyImageToClipboard(png).then((ok) => {
					debugLog("webview reply", `requestId=${requestId} ok=${ok}`);
					void panel.webview.postMessage({
						type: "xboct-log:copy-image-result",
						requestId,
						ok,
					});
				});
			}
		}
	});

	panel.onDidDispose(
		() => {
			messages.dispose();

			if (current === panel) {
				current = undefined;
			}
			void shutdownGateway(panel).catch((error) => {
				console.error("xboct-log: cannot close the board gateway", error);
			});
		},
		null,
		context.subscriptions,
	);

	current = panel;
}

export async function render(
	panel: vscode.WebviewPanel,
	context: vscode.ExtensionContext,
): Promise<void> {
	const request = ++renderRequest;
	const target = serverTarget();

	if (target.kind === "invalid") {
		await shutdownGateway(panel);
		if (request !== renderRequest || current !== panel) return;
		panel.webview.html = offlineHtml(
			"Адрес сервера некорректен.",
			target.value,
			undefined,
		);
		return;
	}

	panel.webview.html = checkingHtml(target);
	const health = await checkHealth(target.url);
	if (request !== renderRequest || current !== panel) return;

	if (health.kind === "ready") {
		let board: ActiveBoard | undefined;
		try {
			board = await ensureGateway(panel, target.url, context.secrets);
		} catch (error) {
			debugLog(
				"gateway start",
				error instanceof Error ? error.message : "unknown error",
			);
			if (request !== renderRequest || current !== panel) return;
			panel.webview.html = offlineHtml(
				"Не удалось открыть подключение к серверу.",
				target.url,
				target,
			);
			return;
		}
		if (board === undefined || request !== renderRequest || current !== panel) {
			return;
		}
		panel.webview.html = boardHtml(currentTheme(), board.gateway.origin);
		return;
	}

	await shutdownGateway(panel);
	if (request !== renderRequest || current !== panel) return;
	const reason =
		health.kind === "unreachable"
			? "Сервер не отвечает."
			: "По адресу отвечает не Xboct Log.";
	panel.webview.html = offlineHtml(reason, target.url, target);
}

function isMessage(message: unknown, type: string): boolean {
	return (
		typeof message === "object" &&
		message !== null &&
		(message as { type?: unknown }).type === type
	);
}

function isServerUrl(value: string, target: ValidServerTarget): boolean {
	try {
		return new URL(value).origin === target.origin;
	} catch {
		return false;
	}
}

const EXTERNAL_PROTOCOLS = new Set(["http:", "https:", "mailto:"]);

function isExternalUrl(value: string): boolean {
	try {
		return EXTERNAL_PROTOCOLS.has(new URL(value).protocol);
	} catch {
		return false;
	}
}

function escapeHtml(value: string): string {
	return value
		.replace(/&/g, "&amp;")
		.replace(/</g, "&lt;")
		.replace(/>/g, "&gt;")
		.replace(/"/g, "&quot;");
}

function page(
	body: string,
	script: string,
	frameOrigin: string | undefined,
): string {
	const nonce = randomBytes(16).toString("hex");
	const frameSrc = frameOrigin === undefined ? "'none'" : frameOrigin;

	return `<!DOCTYPE html>
<html lang="ru">
	<head>
		<meta charset="utf-8" />
		<meta
			http-equiv="Content-Security-Policy"
			content="default-src 'none'; frame-src ${frameSrc}; script-src 'nonce-${nonce}'; style-src 'unsafe-inline'"
		/>
		<style>
			body {
				display: grid;
				place-content: center;
				gap: 0.75rem;
				box-sizing: border-box;
				height: 100vh;
				margin: 0;
				padding: 2rem;
				font-family: var(--vscode-font-family);
				font-size: var(--vscode-font-size);
				color: var(--vscode-foreground);
				background: var(--vscode-editor-background);
				text-align: center;
			}

			h1 {
				margin: 0;
				font-size: 1.1em;
				font-weight: 600;
			}

			p {
				margin: 0;
				color: var(--vscode-descriptionForeground);
			}

			code {
				padding: 0.1em 0.35em;
				border-radius: 3px;
				font-family: var(--vscode-editor-font-family);
				background: var(--vscode-textCodeBlock-background);
			}

			.actions {
				display: flex;
				flex-wrap: wrap;
				justify-content: center;
				gap: 0.5rem;
			}

			button {
				padding: 0.35em 1em;
				border: 0;
				border-radius: 3px;
				font: inherit;
				color: var(--vscode-button-foreground);
				background: var(--vscode-button-background);
				cursor: pointer;
			}

			button:hover {
				background: var(--vscode-button-hoverBackground);
			}

			button.secondary {
				color: var(--vscode-button-secondaryForeground);
				background: var(--vscode-button-secondaryBackground);
			}

			button.secondary:hover {
				background: var(--vscode-button-secondaryHoverBackground);
			}

			button:disabled {
				opacity: 0.5;
				cursor: default;
			}
		</style>
	</head>
	<body>
		${body}
		<script nonce="${nonce}">
			const api = acquireVsCodeApi();
			${script}
		</script>
	</body>
</html>`;
}

function boardHtml(theme: "light" | "dark", frameOrigin: string): string {
	const src = escapeHtml(`${frameOrigin}/?theme=${theme}`);

	return page(
		`<iframe id="board" src="${src}" allow="clipboard-write" style="position:fixed;inset:0;border:0;width:100%;height:100%"></iframe>`,
		`
			const frame = document.getElementById("board");
			const base = frame.getAttribute("src");

			window.addEventListener("message", (event) => {
				const data = event.data;
				if (!data || typeof data !== "object") return;

				if (data.type === "xboct-log:theme") {
					frame.contentWindow.postMessage(data, "*");
				}

				if (data.type === "xboct-log:reload") {
					frame.setAttribute("src", base + "&_=" + Date.now());
				}

				if (data.type === "xboct-log:next-tab") {
					api.postMessage({ type: "xboct-log:next-tab" });
				}

				if (data.type === "xboct-log:prev-tab") {
					api.postMessage({ type: "xboct-log:prev-tab" });
				}

				if (data.type === "xboct-log:open-media") {
					api.postMessage({ type: "xboct-log:open-media", url: data.url });
				}

				if (data.type === "xboct-log:open-external") {
					api.postMessage({
						type: "xboct-log:open-external",
						url: data.url,
					});
				}

				if (data.type === "xboct-log:open-file") {
					api.postMessage({
						type: "xboct-log:open-file",
						repo: data.repo,
						path: data.path,
					});
				}

				if (data.type === "xboct-log:copy-image") {
					api.postMessage({
						type: "xboct-log:copy-image",
						requestId: data.requestId,
						png: data.png,
					});
				}

				if (data.type === "xboct-log:copy-image-result") {
					frame.contentWindow.postMessage(data, "*");
				}
			});
		`,
		frameOrigin,
	);
}

function checkingHtml(target: ValidServerTarget): string {
	return page(`<h1>Xboct Log</h1><p>Проверяю сервер…</p>`, "", target.origin);
}

function offlineHtml(
	reason: string,
	address: string,
	target: ValidServerTarget | undefined,
): string {
	const browserButton =
		target === undefined
			? ""
			: `<button id="browser" class="secondary">Открыть в браузере</button>`;

	return page(
		`
			<h1>Xboct Log не отвечает</h1>
			<p>${escapeHtml(reason)} Адрес: <code>${escapeHtml(address)}</code></p>
			<div class="actions">
				<button id="retry">Проверить снова</button>
				${browserButton}
				<button id="settings" class="secondary">Настройки</button>
			</div>
		`,
		`
			const buttons = ["retry", "browser", "settings"];

			for (const id of buttons) {
				const button = document.getElementById(id);
				if (!button) continue;
				button.addEventListener("click", () => {
					api.postMessage({ type: "xboct-log:" + id });
					if (id === "retry") {
						button.disabled = true;
						button.textContent = "Проверяю…";
					}
				});
			}

			window.addEventListener("message", (event) => {
				const data = event.data;
				if (data && data.type === "xboct-log:reload") {
					api.postMessage({ type: "xboct-log:retry" });
				}
			});
		`,
		target?.origin,
	);
}
