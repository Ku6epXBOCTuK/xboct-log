import * as vscode from "vscode";

export const VIEW_TYPE = "xboctLog";
export const DEFAULT_SERVER_URL = __PRODUCT_DEFAULT_SERVER_URL__;

export interface ValidServerTarget {
	kind: "valid";
	url: string;
	origin: string;
}

export type ServerTarget =
	| ValidServerTarget
	| { kind: "invalid"; value: string };

export function configuration(): vscode.WorkspaceConfiguration {
	return vscode.workspace.getConfiguration(VIEW_TYPE);
}

export function serverTarget(): ServerTarget {
	const configured = configuration().get<string>(
		"serverUrl",
		DEFAULT_SERVER_URL,
	);
	const value = configured.trim();

	try {
		const parsed = new URL(value);
		if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
			return { kind: "invalid", value };
		}

		return {
			kind: "valid",
			url: parsed.toString().replace(/\/+$/, ""),
			origin: parsed.origin,
		};
	} catch {
		return { kind: "invalid", value };
	}
}

export function currentTheme(): "light" | "dark" {
	const kind = vscode.window.activeColorTheme.kind;
	const light =
		kind === vscode.ColorThemeKind.Light ||
		kind === vscode.ColorThemeKind.HighContrastLight;

	return light ? "light" : "dark";
}
