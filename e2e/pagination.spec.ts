import { expect, test } from "@playwright/test";
import { createFixture } from "./support.ts";

const f = createFixture("paging");
const project = `${f.project}-pages`;

test.beforeAll(async ({ request }) => {
	await f.seed(request);
	await f.callTool(request, "projects_create", {
		project_id: project,
		name: "Paging",
		prefix: `${f.prefix}P`,
	});
	await f.callTool(request, "tasks_create_many", {
		items: Array.from({ length: 74 }, (_, index) => ({
			project_id: project,
			title: `Paged task ${index + 1}`,
			description: "x".repeat(4_000),
			status: "open",
		})),
	});
});

test("the UI uses the server page size and shows every task once", async ({
	page,
}) => {
	await page.goto(`/tasks/project/${project}`);
	await expect(page.locator("tr[data-task-id]")).toHaveCount(50);
	await expect(page.locator(".pager .muted")).toHaveText("1–50 of 74");

	const first = await f.taskIds(page);
	await page.getByRole("button", { name: "Next page" }).click();
	await expect(page.locator("tr[data-task-id]")).toHaveCount(24);
	await expect(page.locator(".pager .muted")).toHaveText("51–74 of 74");

	const second = await f.taskIds(page);
	expect(new Set([...first, ...second]).size).toBe(74);
});

test("the deleted page sorts by id in both directions", async ({
	page,
	request,
}) => {
	const deletedProject = `${f.project}-deleted`;
	await f.callTool(request, "projects_create", {
		project_id: deletedProject,
		name: "Deleted",
		prefix: `${f.prefix}D`,
	});

	for (let index = 0; index < 5; index += 1) {
		const created = await f.callTool<{ id: string }>(request, "tasks_create", {
			project_id: deletedProject,
			title: `Deleted task ${index + 1}`,
			status: "open",
		});
		await f.callTool(request, "tasks_delete", { task_id: created.id });
	}

	await page.goto(`/deleted/project/${deletedProject}`);
	await expect(page.locator("tr[data-task-id]")).toHaveCount(5);

	const sortById = page.locator('button.sort-button[title="Sort by ID"]');
	const numbers = async () => {
		const ids = await page
			.locator("tr[data-task-id]")
			.evaluateAll((rows) =>
				rows
					.filter((row) => row.textContent?.includes("Deleted task"))
					.map((row) => row.getAttribute("data-task-id") ?? ""),
			);
		return ids.map((id) => Number(id.split("-")[1]));
	};

	await sortById.click();
	await expect
		.poll(async () => {
			const values = await numbers();
			return values.every(
				(value, index) => index === 0 || values[index - 1] >= value,
			);
		})
		.toBe(true);

	await sortById.click();
	await expect
		.poll(async () => {
			const values = await numbers();
			return values.every(
				(value, index) => index === 0 || values[index - 1] <= value,
			);
		})
		.toBe(true);
});

test("paged rows show the blocked reason and no epic badge on plain tasks", async ({
	page,
	request,
}) => {
	const badgeProject = `${f.project}-badges`;
	await f.callTool(request, "projects_create", {
		project_id: badgeProject,
		name: "Badges",
		prefix: `${f.prefix}B`,
	});
	await f.callTool(request, "tasks_create", {
		project_id: badgeProject,
		title: "Plain task",
		status: "open",
	});
	await f.callTool(request, "tasks_create", {
		project_id: badgeProject,
		title: "Blocked task",
		status: "blocked",
		blocked_reason: "waiting for review",
	});

	await page.goto(`/tasks/project/${badgeProject}`);
	const plain = page
		.locator("tr[data-task-id]")
		.filter({ hasText: "Plain task" });
	await expect(plain).toHaveCount(1);
	await expect(
		plain.getByRole("button", { name: "Show tasks of this epic" }),
	).toHaveCount(0);

	const blocked = page
		.locator("tr[data-task-id]")
		.filter({ hasText: "Blocked task" });
	await blocked
		.getByRole("button", { name: "Waiting for: waiting for review" })
		.hover();
	await expect(blocked.getByRole("note")).toHaveText(
		"Waiting for: waiting for review",
	);
});
