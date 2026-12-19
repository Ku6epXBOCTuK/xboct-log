import { describe, expect, it } from "vitest";
import type { AuthState } from "#lib/api/auth/session.ts";
import {
	allows,
	isStandalonePath,
	pageFor,
	pageForPath,
} from "#lib/navigation/pages.ts";

const ORIGIN = "http://127.0.0.1:45881";
const local: AuthState = { mode: "local", origin: ORIGIN };
const anonymous: AuthState = {
	mode: "required",
	origin: ORIGIN,
	session: null,
};
const member: AuthState = {
	mode: "required",
	origin: ORIGIN,
	session: { username: "alice", role: "member" },
};
const admin: AuthState = {
	mode: "required",
	origin: ORIGIN,
	session: { username: "root", role: "admin" },
};

describe("page access", () => {
	it("keeps account management remote and administrator only", () => {
		expect(allows(local, "accountsAdmin")).toBe(false);
		expect(allows(anonymous, "accountsAdmin")).toBe(false);
		expect(allows(member, "accountsAdmin")).toBe(false);
		expect(allows(admin, "accountsAdmin")).toBe(true);
	});

	it("lets local mode and administrators use tracker administration", () => {
		expect(allows(local, "trackerAdmin")).toBe(true);
		expect(allows(member, "trackerAdmin")).toBe(false);
		expect(allows(admin, "trackerAdmin")).toBe(true);
	});

	it("requires a signed-in session for ordinary pages", () => {
		expect(allows(local, "signedIn")).toBe(true);
		expect(allows(anonymous, "signedIn")).toBe(false);
		expect(allows(member, "signedIn")).toBe(true);
		expect(allows(admin, "signedIn")).toBe(true);
	});
});

describe("page metadata", () => {
	it("finds pages by path, including nested routes", () => {
		expect(pageForPath("/users")?.path).toBe("/users");
		expect(pageForPath("/activity/project/inbox")?.path).toBe("/activity");
		expect(pageForPath("/unknown")).toBeNull();
	});

	it("marks only standalone pages as standalone", () => {
		expect(isStandalonePath("/users")).toBe(true);
		expect(isStandalonePath("/account")).toBe(true);
		expect(isStandalonePath("/plans")).toBe(false);
	});

	it("exposes the access requirement for each navigation item", () => {
		expect(pageFor("users").access).toBe("accountsAdmin");
		expect(pageFor("backups").access).toBe("trackerAdmin");
		expect(pageFor("account").access).toBe("signedIn");
	});
});
