import { expect, type Page, test } from "@playwright/test";

type AuthState =
	| { mode: "local" }
	| { mode: "required"; session: { username: string; role: "member" } | null };

async function mockAuth(page: Page, initial: AuthState) {
	let state = initial;
	await page.route(/\/api\/auth\/(state|login|logout)$/, async (route) => {
		const request = route.request();
		const pathname = new URL(request.url()).pathname;
		if (pathname === "/api/auth/state") {
			await route.fulfill({ json: state });
			return;
		}
		if (pathname === "/api/auth/login") {
			const body = request.postDataJSON() as { username: string };
			state = {
				mode: "required",
				session: { username: body.username, role: "member" },
			};
			await route.fulfill({
				json: { ok: true, username: body.username, token: "e2e-token" },
			});
			return;
		}
		state = { mode: "required", session: null };
		await route.fulfill({ json: { ok: true } });
	});
}

async function signIn(page: Page, username: string) {
	await page.getByLabel("Username").fill(username);
	await page.getByLabel("Password").fill("correct horse battery");
	await page.getByRole("button", { name: "Sign in", exact: true }).click();
}

test("a user can sign out and enter another account", async ({ page }) => {
	await mockAuth(page, { mode: "required", session: null });
	await page.goto("/login");
	await signIn(page, "alice");

	await expect(page).toHaveURL(/\/tasks$/);
	await expect(page.getByTestId("session-username")).toContainText("alice");

	await page.getByTestId("sign-out").click();
	await expect(page).toHaveURL(/\/login$/);
	await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();

	await signIn(page, "bob");
	await expect(page).toHaveURL(/\/tasks$/);
	await expect(page.getByTestId("session-username")).toContainText("bob");
});

test("the login page shows the current account and offers to switch", async ({
	page,
}) => {
	await mockAuth(page, {
		mode: "required",
		session: { username: "alice", role: "member" },
	});
	await page.goto("/login");

	await expect(page.getByTestId("session-username")).toContainText("alice");
	await expect(
		page.getByRole("button", { name: "Sign out and switch account" }),
	).toBeVisible();
	await page.getByTestId("sign-out").click();

	await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
});

test("the login page is not shown when authentication is disabled", async ({
	page,
}) => {
	await mockAuth(page, { mode: "local" });
	await page.goto("/login");

	await expect(page).toHaveURL(/\/tasks$/);
	await expect(page.getByTestId("session-control")).toHaveCount(0);
});
