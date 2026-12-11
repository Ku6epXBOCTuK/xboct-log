import { expect, test } from "@playwright/test";
import { createFixture } from "./support.ts";

const f = createFixture("paging");
let pagedProject = "";

test.beforeAll(async ({ request }) => {
	await f.init(request);
	pagedProject = (
		await f.callTool<{ id: string }>(request, "projects_create", {
			name: "Paging",
			prefix: `${f.prefix}P`,
		})
	).id;
	await f.callTool(request, "tasks_create_many", {
		items: Array.from({ length: 74 }, (_, index) => ({
			project_id: pagedProject,
			title: `Paged task ${index + 1}`,
			description: `paged task ${index + 1}`,
			status: "open",
		})),
	});
});

test("the UI uses the server page size and shows every task once", async ({
	page,
}) => {
	await page.goto(`/tasks/project/${pagedProject}`);
	await expect(page.locator("tr[data-task-id]")).toHaveCount(50);
	await expect(page.locator(".pager .muted")).toHaveText("1–50 of 74");

	const first = await f.taskIds(page);
	await page.getByRole("button", { name: "Next page" }).click();
	await expect(page.locator("tr[data-task-id]")).toHaveCount(24);
	await expect(page.locator(".pager .muted")).toHaveText("51–74 of 74");

	const second = await f.taskIds(page);
	expect(new Set([...first, ...second]).size).toBe(74);
});

test("the deleted page reorders rows when sorted by id", async ({
	page,
	request,
}) => {
	const project = (
		await f.callTool<{ id: string }>(request, "projects_create", {
			name: "Deleted",
			prefix: `${f.prefix}D`,
		})
	).id;
	for (let index = 0; index < 5; index += 1) {
		const created = await f.callTool<{ id: string }>(request, "tasks_create", {
			project_id: project,
			title: `Deleted task ${index + 1}`,
			status: "open",
		});
		await f.callTool(request, "tasks_delete", { task_id: created.id });
	}

	await page.goto(`/deleted/project/${project}`);
	await expect(page.locator("tr[data-task-id]")).toHaveCount(5);
	const initial = (await f.taskIds(page))[0];
	const sortById = page.locator('button.sort-button[title="Sort by ID"]');
	await sortById.click();
	await sortById.click();
	await expect.poll(async () => (await f.taskIds(page))[0]).not.toBe(initial);
});

test("a blocked row shows its reason on a paged task list", async ({
	page,
	request,
}) => {
	const project = (
		await f.callTool<{ id: string }>(request, "projects_create", {
			name: "Badges",
			prefix: `${f.prefix}B`,
		})
	).id;
	await f.callTool(request, "tasks_create", {
		project_id: project,
		title: "Blocked task",
		status: "blocked",
		blocked_reason: "waiting for review",
	});

	await page.goto(`/tasks/project/${project}`);
	const blocked = page
		.locator("tr[data-task-id]")
		.filter({ hasText: "Blocked task" });
	await expect(blocked).toHaveCount(1);
	await blocked
		.getByRole("button", { name: "Manual block: waiting for review" })
		.hover();
	await expect(blocked.getByRole("note")).toHaveText(
		"Manual block: waiting for review",
	);
});
