import { describe, expect, it } from "vitest";
import { authRedirect } from "./routing.ts";
import type { AuthState } from "./session.ts";

const local: AuthState = { mode: "local" };
const anonymous: AuthState = { mode: "required", session: null };
const signedIn: AuthState = {
	mode: "required",
	session: { username: "alice", role: "member" },
};

describe("authRedirect", () => {
	it("does not show the login page when authentication is disabled", () => {
		expect(authRedirect(local, "/login")).toBe("/");
		expect(authRedirect(local, "/tasks")).toBeNull();
	});

	it("sends an anonymous visitor to the login page", () => {
		expect(authRedirect(anonymous, "/tasks")).toBe("/login");
		expect(authRedirect(anonymous, "/")).toBe("/login");
		expect(authRedirect(anonymous, "/login")).toBeNull();
	});

	it("keeps a signed-in user in the app and lets them open the login page", () => {
		expect(authRedirect(signedIn, "/tasks")).toBeNull();
		expect(authRedirect(signedIn, "/login")).toBeNull();
	});
});
