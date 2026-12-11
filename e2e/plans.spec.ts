import { expect, test } from "@playwright/test";
import { createFixture, createPlanWithTask, openPlan } from "./support.ts";

test.describe.configure({ mode: "serial" });

const f = createFixture("plans");
const { suffix, created, callTool } = f;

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

	const status = page.getByRole("button", { name: "Plan status" });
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
	await expect(page.getByRole("button", { name: "Plan status" })).toContainText(
		"Done",
	);
});
