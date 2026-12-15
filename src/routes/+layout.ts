import { redirect } from "@sveltejs/kit";
import { authRedirect } from "#lib/api/auth/routing.ts";
import { fetchAuthState } from "#lib/api/auth/session.ts";
import type { LayoutLoad } from "./$types";

export const ssr = false;

export const load: LayoutLoad = async ({ url }) => {
	const auth = await fetchAuthState();
	const target = authRedirect(auth, url.pathname);
	if (target !== null) redirect(307, target);
	return { auth };
};
