import { describe, expect, it } from "vitest";
import { authRedirect, safeNext } from "./routing.ts";
import type { AuthState } from "./session.ts";

const ORIGIN = "http://127.0.0.1:45881";
const local: AuthState = { mode: "local", origin: ORIGIN };
const anonymous: AuthState = {
	mode: "required",
	origin: ORIGIN,
	session: null,
};
const signedIn: AuthState = {
	mode: "required",
	origin: ORIGIN,
	session: { username: "alice", role: "member" },
};
const admin: AuthState = {
	mode: "required",
	origin: ORIGIN,
	session: { username: "root", role: "admin" },
};

describe("authRedirect", () => {
	it("does not show the login page when authentication is disabled", () => {
		expect(authRedirect(local, "/login")).toBe("/");
		expect(authRedirect(local, "/tasks")).toBeNull();
		expect(authRedirect(local, "/backups")).toBeNull();
		expect(authRedirect(local, "/activity")).toBeNull();
		expect(authRedirect(local, "/users")).toBe("/tasks");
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

	it("redirects a member away from administrator pages", () => {
		expect(authRedirect(signedIn, "/users")).toBe("/tasks");
		expect(authRedirect(signedIn, "/backups")).toBe("/tasks");
		expect(authRedirect(signedIn, "/activity")).toBe("/tasks");
		expect(authRedirect(signedIn, "/account")).toBeNull();
	});

	it("lets an administrator open every instance page", () => {
		expect(authRedirect(admin, "/users")).toBeNull();
		expect(authRedirect(admin, "/backups")).toBeNull();
		expect(authRedirect(admin, "/activity")).toBeNull();
	});

	it("lets anonymous visitors reach the consent page", () => {
		expect(authRedirect(anonymous, "/oauth/consent")).toBeNull();
	});

	it("accepts only same-origin paths as the next login target", () => {
		expect(safeNext("/oauth/authorize?client_id=x")).toBe(
			"/oauth/authorize?client_id=x",
		);
		expect(safeNext("https://evil.example")).toBe("/");
		expect(safeNext("//evil.example")).toBe("/");
		expect(safeNext(null)).toBe("/");
	});
});
