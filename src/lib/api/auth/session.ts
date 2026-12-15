import type { Body, Reply } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export async function fetchAuthState(): Promise<Reply<"auth_state">> {
	return unwrap<Reply<"auth_state">>(await client.GET(apiPath("auth/state")));
}

export async function login(username: string, password: string): Promise<void> {
	const body: Body<"auth_login"> = { username, password };
	unwrap(await client.POST(apiPath("auth/login"), { body }));
}

export async function logout(): Promise<void> {
	unwrap(await client.POST(apiPath("auth/logout")));
}
