import { allows, pageForPath } from "#lib/navigation/pages.ts";
import type { AuthState } from "./session.ts";

const PUBLIC_PATHS = new Set(["/login", "/oauth/consent"]);

export function authRedirect(auth: AuthState, pathname: string): string | null {
	if (auth.mode === "local") {
		if (pathname === "/login") return "/";
		const page = pageForPath(pathname);
		return page !== null && !allows(auth, page.access) ? "/tasks" : null;
	}
	if (PUBLIC_PATHS.has(pathname)) return null;
	if (auth.session === null) return "/login";
	const page = pageForPath(pathname);
	return page !== null && !allows(auth, page.access) ? "/tasks" : null;
}

export function safeNext(raw: string | null | undefined): string {
	if (raw === null || raw === undefined) return "/";
	if (!raw.startsWith("/") || raw.startsWith("//") || raw.startsWith("/\\")) {
		return "/";
	}
	return raw;
}
