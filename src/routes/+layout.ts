import { redirect } from "@sveltejs/kit";
import { fetchAuthState } from "#lib/api/auth/session.ts";
import type { LayoutLoad } from "./$types";

export const ssr = false;

export const load: LayoutLoad = async ({ url }) => {
	const auth = await fetchAuthState();
	if (
		url.pathname !== "/login" &&
		auth.mode === "required" &&
		!auth.authenticated
	) {
		redirect(307, "/login");
	}
	return { auth };
};
