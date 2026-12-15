import type { AuthState } from "./session.ts";

export function authRedirect(auth: AuthState, pathname: string): string | null {
	if (auth.mode === "local") return pathname === "/login" ? "/" : null;
	if (pathname === "/login") return null;
	return auth.session === null ? "/login" : null;
}
