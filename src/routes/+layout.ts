import { redirect } from "@sveltejs/kit";
import { fetchAuthState } from "#lib/auth/session.ts";
import type { LayoutLoad } from "./$types";

export const ssr = false;

export const load: LayoutLoad = async ({ fetch, url }) => {
	const auth = await fetchAuthState(fetch);
	if (
		url.pathname !== "/login" &&
		auth.mode === "required" &&
		!auth.authenticated
	) {
		redirect(307, "/login");
	}
	return { auth };
};
