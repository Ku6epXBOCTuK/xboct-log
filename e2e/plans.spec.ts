import { expect, type Page, test } from "@playwright/test";
import { createFixture, createPlanWithTask, openPlan } from "./support.ts";

test.describe.configure({ mode: "serial" });

const f = createFixture("plans");
const { suffix, created, callTool } = f;

async function createDonePlan(page: Page, name: string) {
	await page.getByLabel("New plan name").fill(name);
	await page.getByRole("button", { name: "New plan status" }).click();
	await page.getByRole("option", { name: "Done" }).click();
	await page.getByRole("button", { name: "Create", exact: true }).click();
}

test.beforeAll(async ({ request }) => {
	await f.init(request);
	await f.seedProject(request);
	await f.seedTask(request, "open");
	await f.seedTask(request, "blocker");
	const blocked = await f.seedTask(request, "blocked");
	await callTool(request, "tasks_add_blocker", {
		task_id: blocked,
		blocked_by: created.blocker,
	});
});

test("a plan is created and filled from the plans page", async ({ page }) => {
	const name = `UI Plan ${suffix}`;
	await createPlanWithTask(page, name, created.open);

	await page.goto(`/tasks/${created.open}`);
	const panel = page.getByRole("complementary", { name: "Task details" });
	await expect(panel.getByText(name, { exact: true })).toBeVisible();
});

test("a plan is created directly in a closed status", async ({
	page,
	request,
}) => {
	const name = `UI Closed ${suffix}`;
	await page.goto("/plans");
	await page
		.getByRole("radiogroup", { name: "Status filter" })
		.getByRole("radio", { name: "Closed" })
		.click();
	await page.getByLabel("New plan name").fill(name);
	await page.getByRole("button", { name: "New plan status" }).click();
	await page.getByRole("option", { name: "Done" }).click();
	await page.getByRole("button", { name: "Create", exact: true }).click();

	const row = page.getByTestId("plan-row").filter({ hasText: name });
	await expect(row).toBeVisible();
	await expect(row).toContainText("done");
	const key = (await row.locator(".plan-key").textContent())?.trim();
	expect(key).toBeTruthy();
	const stored = await callTool(request, "plans_get", { plan_id: key });
	expect(stored.status).toBe("done");
});

test("a created plan in another group keeps the filter and offers a switch", async ({
	page,
}) => {
	const name = `UI Hidden ${suffix}`;
	await page.goto("/plans");
	const filter = page.getByRole("radiogroup", { name: "Status filter" });
	await expect(filter.getByRole("radio", { name: "Active" })).toBeChecked();

	await createDonePlan(page, name);

	const notice = page.getByTestId("hidden-plan-notice");
	await expect(notice).toBeVisible();
	await expect(notice).toContainText("Closed plans");
	await expect(filter.getByRole("radio", { name: "Active" })).toBeChecked();
	await expect(
		page.getByTestId("plan-row").filter({ hasText: name }),
	).toHaveCount(0);

	await notice.getByRole("button", { name: "Show closed plans" }).click();

	await expect(filter.getByRole("radio", { name: "Closed" })).toBeChecked();
	await expect(
		page.getByTestId("plan-row").filter({ hasText: name }),
	).toBeVisible();
});

test("the hidden-plan notice disappears after five seconds", async ({
	page,
}) => {
	const name = `UI Notice ${suffix}`;
	await page.goto("/plans");
	await createDonePlan(page, name);

	const notice = page.getByTestId("hidden-plan-notice");
	await expect(notice).toBeVisible();
	await expect(notice).toBeHidden({ timeout: 7000 });
	await expect(
		page
			.getByRole("radiogroup", { name: "Status filter" })
			.getByRole("radio", { name: "Active" }),
	).toBeChecked();
});

test("a plan item shows its blocker and asks before removal", async ({
	page,
}) => {
	const name = `UI Blockers ${suffix}`;
	await createPlanWithTask(page, name, created.blocked);
	const card = page
		.getByTestId("plan-item")
		.filter({ hasText: created.blocked });
	await expect(card).toContainText("blocked");
	await expect(card.locator(".item-blockers a")).toHaveAttribute(
		"href",
		new RegExp(created.blocker),
	);

	await card.getByRole("button", { name: "Remove" }).click();
	const dialog = page.getByRole("dialog", {
		name: `Remove ${created.blocked} from the plan?`,
	});
	await expect(dialog).toBeVisible();
	await dialog.getByRole("button", { name: "Cancel" }).click();
	await expect(card).toBeVisible();

	await card.getByRole("button", { name: "Remove" }).click();
	await dialog.getByRole("button", { name: "Remove", exact: true }).click();
	await expect(card).toHaveCount(0);
});

test("the filter and the open plan survive navigation away and back", async ({
	page,
	request,
}) => {
	const name = `UI Persist ${suffix}`;
	await callTool(request, "plans_create", { name, status: "done" });
	await page.goto("/plans");
	await page
		.getByRole("radiogroup", { name: "Status filter" })
		.getByRole("radio", { name: "Closed" })
		.click();
	const row = page.getByTestId("plan-row").filter({ hasText: name });
	await expect(row).toBeVisible();
	await row.locator(".plan-link").click();
	await expect(page.getByRole("heading", { name, exact: true })).toBeVisible();

	await page.getByTestId("nav-item-tasks").click();
	await expect(page).toHaveURL(/\/tasks$/);
	await page.getByTestId("nav-item-plans").click();

	await expect(
		page
			.getByRole("radiogroup", { name: "Status filter" })
			.getByRole("radio", { name: "Closed" }),
	).toBeChecked();
	await expect(page.getByRole("heading", { name, exact: true })).toBeVisible();
	await expect(
		page.getByTestId("plan-row").filter({ hasText: name }),
	).toHaveClass(/active/);
});

test("the plan status changes from the detail head", async ({
	page,
	request,
}) => {
	const name = `UI Status ${suffix}`;
	const plan = await callTool(request, "plans_create", {
		name,
		status: "backlog",
	});
	await openPlan(page, name);

	const status = page.getByRole("button", {
		name: "Plan status",
		exact: true,
	});
	await expect(status).toContainText("Backlog");
	await status.click();
	await page.getByRole("option", { name: "Done" }).click();
	await expect(status).toContainText("Done");
	const stored = await callTool(request, "plans_get", { plan_id: plan.id });
	expect(stored.status).toBe("done");

	await page.reload();
	await page
		.getByRole("radiogroup", { name: "Status filter" })
		.getByRole("radio", { name: "All" })
		.click();
	await page
		.locator(".plan-row")
		.filter({ hasText: name })
		.locator(".plan-link")
		.click();
	await expect(
		page.getByRole("button", { name: "Plan status", exact: true }),
	).toContainText("Done");
});

test("a filter or search change sends one plans list request", async ({
	page,
}) => {
	await page.goto("/plans");
	await expect(
		page.getByRole("radiogroup", { name: "Status filter" }),
	).toBeVisible();

	const requests: string[] = [];
	page.on("request", (request) => {
		if (request.url().includes("/api/plans_list")) requests.push(request.url());
	});
	const listResponse = () =>
		page.waitForResponse(
			(response) =>
				response.url().includes("/api/plans_list") &&
				response.request().method() === "POST",
		);

	const filterResponse = listResponse();
	await page
		.getByRole("radiogroup", { name: "Status filter" })
		.getByRole("radio", { name: "Closed" })
		.click();
	await filterResponse;
	expect(requests).toHaveLength(1);

	requests.length = 0;
	const searchResponse = listResponse();
	await page.getByLabel("Search plans").fill("a");
	await searchResponse;
	expect(requests).toHaveLength(1);
});
