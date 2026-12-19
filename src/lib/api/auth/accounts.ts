import type { Body, Reply } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export type AccountList = Reply<"account_list">;
export type AccountDetails = Reply<"account_get">;
export type AccountSummary = AccountList["accounts"][number];
export type AccountCreateInput = Body<"account_create">;

export async function fetchAccounts(): Promise<AccountList> {
	return unwrap(await client.GET(apiPath("accounts")));
}

export async function fetchAccount(username: string): Promise<AccountDetails> {
	return unwrap(
		await client.GET(apiPath("accounts/{username}"), {
			params: { path: { username } },
		}),
	);
}

export async function createAccount(
	input: AccountCreateInput,
): Promise<AccountSummary> {
	return unwrap(await client.POST(apiPath("accounts"), { body: input }));
}

export async function resetAccountPassword(
	username: string,
	password: string,
): Promise<void> {
	const body: Body<"account_password_reset"> = { password };
	unwrap(
		await client.POST(apiPath("accounts/{username}/password-reset"), {
			params: { path: { username } },
			body,
		}),
	);
}

export async function revokeAccountSessions(username: string): Promise<void> {
	unwrap(
		await client.DELETE(apiPath("accounts/{username}/sessions"), {
			params: { path: { username } },
		}),
	);
}

export async function revokeAccountTokensAndOAuth(
	username: string,
): Promise<void> {
	unwrap(
		await client.DELETE(
			apiPath("accounts/{username}/tokens-and-oauth-grants"),
			{
				params: { path: { username } },
			},
		),
	);
}
