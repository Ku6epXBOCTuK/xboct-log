import type { AuthState } from "./session.ts";

const PUBLIC_PATHS = new Set(["/login", "/oauth/consent"]);

export function authRedirect(auth: AuthState, pathname: string): string | null {
	if (auth.mode === "local") return pathname === "/login" ? "/" : null;
	if (PUBLIC_PATHS.has(pathname)) return null;
	return auth.session === null ? "/login" : null;
}

export function safeNext(raw: string | null | undefined): string {
	if (raw === null || raw === undefined) return "/";
	if (!raw.startsWith("/") || raw.startsWith("//") || raw.startsWith("/\\")) {
		return "/";
	}
	return raw;
}
