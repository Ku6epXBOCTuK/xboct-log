import type { Body, Reply } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export type OAuthGrants = Reply<"oauth_grants">;
export type OAuthConnectedApp = OAuthGrants["apps"][number];
export type OAuthConsent = Reply<"oauth_consent">;
export type OAuthConsentResult = Reply<"oauth_decision">;

export async function fetchConsent(requestId: string): Promise<OAuthConsent> {
	const body: Body<"oauth_consent"> = { requestId };
	return unwrap(await client.POST(apiPath("auth/oauth_consent"), { body }));
}

export async function decideConsent(
	requestId: string,
	allow: boolean,
): Promise<OAuthConsentResult> {
	const body: Body<"oauth_decision"> = { requestId, allow };
	return unwrap(await client.POST(apiPath("auth/oauth_decision"), { body }));
}

export async function fetchConnectedApps(): Promise<OAuthGrants> {
	return unwrap(await client.POST(apiPath("auth/oauth_grants")));
}

export async function revokeConnectedApp(clientId: string): Promise<void> {
	const body: Body<"oauth_grants_revoke"> = { clientId };
	unwrap(await client.POST(apiPath("auth/oauth_grants_revoke"), { body }));
}
