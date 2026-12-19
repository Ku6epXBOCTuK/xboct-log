import { expect, type Page, test } from "@playwright/test";

type Role = "admin" | "member";

interface MockAccount {
	username: string;
	role: Role;
	projects: Array<{ projectId: string; role: "read" | "write" }>;
	sessions: Array<{ id: string; createdAt: number; expiresAt: number }>;
	tokens: Array<{ id: string; name: string; createdAt: number }>;
	apps: Array<{
		clientId: string;
		clientName: string;
		authorizations: number;
		connectedAt: number;
		lastUsedAt: number;
	}>;
}

interface MockState {
	auth:
		| { mode: "local" }
		| {
				mode: "required";
				session: { username: string; role: Role } | null;
		  };
	accounts: MockAccount[];
	urls: string[];
}

function account(username: string, role: Role): MockAccount {
	return {
		username,
		role,
		projects: [{ projectId: "inbox", role: "write" }],
		sessions: [
			{
				id: `session-${username}`,
				createdAt: 1_700_000_000,
				expiresAt: 1_700_080_000,
			},
		],
		tokens: [{ id: `token-${username}`, name: "CI", createdAt: 1_700_000_000 }],
		apps: [
			{
				clientId: `client-${username}`,
				clientName: "Test App",
				authorizations: 1,
				connectedAt: 1_700_000_000,
				lastUsedAt: 1_700_000_100,
			},
		],
	};
}

function signedIn(username: string, role: Role): MockState["auth"] {
	return { mode: "required", session: { username, role } };
}

async function mockApi(page: Page, state: MockState) {
	await page.route("**/api/**", async (route) => {
		const request = route.request();
		const url = new URL(request.url());
		const pathname = url.pathname;
		const method = request.method().toUpperCase();
		state.urls.push(request.url());
		const body =
			request.postData() === null
				? null
				: (request.postDataJSON() as Record<string, unknown>);

		if (pathname === "/api/auth/state") {
			await route.fulfill({ json: state.auth });
			return;
		}
		if (pathname === "/api/auth/oauth_grants" && method === "POST") {
			const username =
				state.auth.mode === "required" ? state.auth.session?.username : null;
			const target = state.accounts.find((item) => item.username === username);
			await route.fulfill({ json: { apps: target?.apps ?? [] } });
			return;
		}
		if (pathname === "/api/auth/password" && method === "PUT") {
			if (body?.currentPassword !== "correct current password") {
				await route.fulfill({
					status: 403,
					json: { kind: "forbidden", message: "current password is incorrect" },
				});
				return;
			}
			const username =
				state.auth.mode === "required" ? state.auth.session?.username : null;
			const target = state.accounts.find((item) => item.username === username);
			if (target !== undefined) {
				target.tokens = [];
				target.apps = [];
				target.sessions = target.sessions.slice(0, 1);
			}
			await route.fulfill({ json: { ok: true } });
			return;
		}
		if (pathname === "/api/accounts" && method === "GET") {
			await route.fulfill({
				json: {
					accounts: state.accounts.map((item) => ({
						username: item.username,
						role: item.role,
						projects: item.projects,
					})),
				},
			});
			return;
		}
		if (pathname === "/api/accounts" && method === "POST") {
			const username = String(body?.username ?? "");
			const role = body?.role === "admin" ? "admin" : "member";
			const created = account(username, role);
			created.projects = [];
			created.sessions = [];
			created.tokens = [];
			created.apps = [];
			state.accounts.push(created);
			await route.fulfill({ json: created });
			return;
		}
		const reset = pathname.match(/^\/api\/accounts\/([^/]+)\/password-reset$/);
		if (reset !== null && method === "POST") {
			const username = decodeURIComponent(reset[1] ?? "");
			const target = state.accounts.find((item) => item.username === username);
			if (target !== undefined) {
				target.sessions = [];
				target.tokens = [];
				target.apps = [];
			}
			if (
				state.auth.mode === "required" &&
				state.auth.session?.username === username
			) {
				state.auth = { mode: "required", session: null };
			}
			await route.fulfill({ json: { ok: true } });
			return;
		}
		const sessions = pathname.match(/^\/api\/accounts\/([^/]+)\/sessions$/);
		if (sessions !== null && method === "DELETE") {
			const username = decodeURIComponent(sessions[1] ?? "");
			const target = state.accounts.find((item) => item.username === username);
			if (target !== undefined) target.sessions = [];
			await route.fulfill({ json: { ok: true } });
			return;
		}
		const tokens = pathname.match(
			/^\/api\/accounts\/([^/]+)\/tokens-and-oauth-grants$/,
		);
		if (tokens !== null && method === "DELETE") {
			const username = decodeURIComponent(tokens[1] ?? "");
			const target = state.accounts.find((item) => item.username === username);
			if (target !== undefined) {
				target.tokens = [];
				target.apps = [];
			}
			await route.fulfill({ json: { ok: true } });
			return;
		}
		const details = pathname.match(/^\/api\/accounts\/([^/]+)$/);
		if (details !== null && method === "GET") {
			const username = decodeURIComponent(details[1] ?? "");
			const target = state.accounts.find((item) => item.username === username);
			if (target === undefined) {
				await route.fulfill({
					status: 404,
					json: { kind: "not_found", message: "account not found" },
				});
				return;
			}
			await route.fulfill({
				json: {
					username: target.username,
					role: target.role,
					projects: target.projects,
					sessions: target.sessions,
					tokens: target.tokens,
					apps: target.apps,
				},
			});
			return;
		}
		await route.continue();
	});
}

function stateWith(
	auth: MockState["auth"],
	accounts: MockAccount[] = [
		account("root", "admin"),
		account("alice", "member"),
	],
): MockState {
	return { auth, accounts, urls: [] };
}

test("an administrator creates a user and revokes its credentials", async ({
	page,
}) => {
	const state = stateWith(signedIn("root", "admin"));
	await mockApi(page, state);
	await page.goto("/users");

	await expect(page.getByRole("heading", { name: "Users" })).toBeVisible();
	await expect(page.getByTestId("nav-item-users")).toBeVisible();
	await page.getByTestId("user-create-username").fill("bob");
	await page.getByTestId("user-create-password").fill("bob secret password");
	await page.getByTestId("user-create-role").selectOption("admin");
	await page.getByTestId("user-create-submit").click();

	await expect(page.getByTestId("users-notice")).toContainText(
		"User bob created.",
	);
	await expect(
		page.getByTestId("user-row").filter({ hasText: "bob" }),
	).toBeVisible();
	await expect(page.getByTestId("user-details")).toContainText("admin");

	await page.getByTestId("user-row").filter({ hasText: "alice" }).click();
	await expect(page.getByTestId("user-sessions")).toBeVisible();
	await expect(page.getByTestId("user-tokens")).toContainText("CI");
	await expect(page.getByTestId("user-apps")).toContainText("Test App");

	await page.getByTestId("user-reset-password").fill("alice new password");
	await page.getByTestId("user-reset-submit").click();
	await page
		.getByRole("dialog")
		.getByRole("button", { name: "Reset password", exact: true })
		.click();
	await expect(page.getByTestId("users-notice")).toContainText(
		"Password for alice reset.",
	);
	await expect(page.getByTestId("user-sessions-empty")).toBeVisible();
	await expect(page.getByTestId("user-tokens-empty")).toBeVisible();
	await expect(page.getByTestId("user-apps-empty")).toBeVisible();

	await page.getByTestId("user-revoke-tokens").click();
	await page
		.getByRole("dialog")
		.getByRole("button", {
			name: "Revoke tokens and OAuth grants",
			exact: true,
		})
		.click();
	await expect(page.getByTestId("user-tokens-empty")).toBeVisible();

	await page.getByTestId("user-revoke-sessions").click();
	await page
		.getByRole("dialog")
		.getByRole("button", { name: "Revoke sessions", exact: true })
		.click();
	await expect(page.getByTestId("user-sessions-empty")).toBeVisible();

	expect(state.urls.some((url) => url.includes("secret password"))).toBe(false);
	expect(state.urls.some((url) => url.includes("new password"))).toBe(false);
});

test("a member and local mode do not see administrator pages", async ({
	page,
}) => {
	const member = stateWith(signedIn("alice", "member"));
	await mockApi(page, member);
	await page.goto("/users");
	await expect(page).toHaveURL(/\/tasks$/);
	await expect(page.getByTestId("nav-item-users")).toHaveCount(0);
	await expect(page.getByTestId("nav-item-backups")).toHaveCount(0);
	await expect(page.getByTestId("nav-item-activity")).toHaveCount(0);

	const local = stateWith({ mode: "local" });
	await page.unroute("**/api/**");
	await mockApi(page, local);
	await page.goto("/users");
	await expect(page).toHaveURL(/\/tasks$/);
	await expect(page.getByTestId("nav-item-users")).toHaveCount(0);
	await expect(page.getByTestId("nav-item-backups")).toHaveCount(1);
});

test("a user changes a password and stays signed in", async ({ page }) => {
	const state = stateWith(signedIn("alice", "member"));
	await mockApi(page, state);
	await page.goto("/account");
	await expect(page.getByTestId("password-change")).toBeVisible();
	await expect(page.getByTestId("oauth-apps")).toContainText("Test App");

	await page.getByTestId("current-password").fill("wrong password");
	await page.getByTestId("new-password").fill("alice new password");
	await page.getByTestId("change-password-submit").click();
	await expect(page.getByText("current password is incorrect")).toBeVisible();
	await expect(page).toHaveURL(/\/account$/);

	await page.getByTestId("current-password").fill("correct current password");
	await page.getByTestId("new-password").fill("alice new password");
	await page.getByTestId("change-password-submit").click();
	await expect(page.getByTestId("password-changed")).toContainText(
		"Password changed.",
	);
	await expect(page.getByTestId("current-password")).toHaveValue("");
	await expect(page.getByTestId("new-password")).toHaveValue("");
	await expect(page.getByTestId("oauth-empty")).toBeVisible();
	await expect(page).toHaveURL(/\/account$/);
	expect(state.auth.mode).toBe("required");
	expect(state.auth.session?.username).toBe("alice");
	expect(state.urls.some((url) => url.includes("alice new password"))).toBe(
		false,
	);
});

test("an administrator resetting its own password signs out", async ({
	page,
}) => {
	const state = stateWith(signedIn("root", "admin"));
	await mockApi(page, state);
	await page.goto("/users");
	await page.getByTestId("user-row").filter({ hasText: "root" }).click();
	await page.getByTestId("user-reset-password").fill("root new password");
	await page.getByTestId("user-reset-submit").click();
	await page
		.getByRole("dialog")
		.getByRole("button", { name: "Reset password", exact: true })
		.click();
	await expect(page).toHaveURL(/\/login$/);
});
