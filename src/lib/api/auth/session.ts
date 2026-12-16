import type { Body, Reply } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export type AuthState = Reply<"auth_state">;

export function sessionUsername(auth: AuthState): string | null {
	if (auth.mode !== "required" || auth.session === null) return null;
	return auth.session.username;
}

export function sessionRole(auth: AuthState): "admin" | "member" | null {
	if (auth.mode !== "required" || auth.session === null) return null;
	return auth.session.role;
}

export async function fetchAuthState(): Promise<AuthState> {
	return unwrap<AuthState>(await client.GET(apiPath("auth/state")));
}

export async function login(username: string, password: string): Promise<void> {
	const body: Body<"auth_login"> = { username, password };
	unwrap(await client.POST(apiPath("auth/login"), { body }));
}

export async function logout(): Promise<void> {
	unwrap(await client.POST(apiPath("auth/logout")));
}
