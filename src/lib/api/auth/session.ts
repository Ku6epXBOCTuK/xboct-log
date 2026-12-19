import type { Body, Reply } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export type AuthState = Reply<"auth_state">;
type SignedInSession = Extract<
	Extract<AuthState, { mode: "required" }>["session"],
	{ username: string }
>;
export type SessionRole = SignedInSession["role"];

export function sessionUsername(auth: AuthState): string | null {
	if (auth.mode !== "required" || auth.session === null) return null;
	return auth.session.username;
}

export function sessionRole(auth: AuthState): SessionRole | null {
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

export async function changePassword(
	currentPassword: string,
	newPassword: string,
): Promise<void> {
	const body: Body<"auth_change_password"> = {
		currentPassword,
		newPassword,
	};
	unwrap(await client.PUT(apiPath("auth/password"), { body }));
}
