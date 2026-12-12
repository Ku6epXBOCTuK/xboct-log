import { expect, test } from "@playwright/test";
import { createFixture } from "./support.ts";

test.describe.configure({ mode: "serial" });

const f = createFixture("tasks");
const { suffix, created } = f;

test.beforeAll(async ({ request }) => f.seed(request));

test("the task list filters by search, status and priority", async ({
	page,
}) => {
	await page.goto(`/tasks/project/${f.project}`);
	await expect(page.getByRole("heading", { name: "UI E2E" })).toBeVisible();
	await expect(page.locator(`[data-task-id="${created.open}"]`)).toContainText(
		"Seeded open task",
	);

	await page.getByLabel("Search tasks").fill("open task");
	await expect(page.locator(`[data-task-id="${created.open}"]`)).toBeVisible();
	await expect(page.locator(`[data-task-id="${created.done}"]`)).toBeHidden();
	await page.getByLabel("Search tasks").fill("");

	const statuses = page.getByRole("group", { name: "Status sets" });
	await statuses.getByRole("button", { name: "closed" }).click();
	await expect(page.locator(`[data-task-id="${created.done}"]`)).toBeVisible();
	await expect(page.locator(`[data-task-id="${created.open}"]`)).toBeHidden();

	await statuses.getByRole("button", { name: "active" }).click();
	await expect(page.locator(`[data-task-id="${created.open}"]`)).toBeVisible();

	const priorities = page.locator(".priority-group");
	await priorities.getByRole("button", { name: "high" }).click();
	await expect(page.locator(`[data-task-id="${created.open}"]`)).toBeVisible();
	await expect(page.locator(`[data-task-id="${created.low}"]`)).toBeHidden();

	await priorities.getByRole("button", { name: "high" }).click();
	await expect(page.locator(`[data-task-id="${created.low}"]`)).toBeVisible();
});

test("a task form creates an assigned task and the panel follows selection", async ({
	page,
}) => {
	await page.goto(`/tasks/project/${f.project}`);
	const panel = page.getByRole("complementary", { name: "Task details" });
	const description = "A task seeded through the rest api";

	await page.locator(`[data-task-id="${created.open}"] .task-id-text`).click();
	await expect(
		panel.getByRole("button", { name: "Edit", exact: true }),
	).toBeVisible();
	await expect(panel.getByText(description)).toBeVisible();
	await panel.getByRole("button", { name: "Edit", exact: true }).click();
	await expect(
		panel.getByRole("textbox", { name: "Description" }),
	).toBeVisible();
	await expect(
		panel.getByRole("button", { name: "Preview", exact: true }),
	).toBeVisible();
	await panel.getByRole("button", { name: "Close task details" }).click();

	await page
		.locator("header")
		.getByRole("button", { name: "New task" })
		.click();
	await expect(
		page.getByRole("button", { name: "Preview", exact: true }),
	).toBeVisible();
	await expect(
		page.getByRole("textbox", { name: "Description" }),
	).toBeVisible();
	await page.locator("#new-task-title").fill("Created through the UI");
	await page.getByRole("button", { name: /Advanced/ }).click();
	await page.locator('[data-role="assignee-manage"]').click();
	const dialog = page.getByRole("dialog", { name: "Assignees" });
	const name = `UI Artist ${suffix}`;
	await dialog.getByLabel("New assignee name").fill(name);
	await dialog.getByRole("button", { name: "Add", exact: true }).click();
	await expect(dialog.getByLabel(`Rename ${name}`)).toHaveValue(name);
	await dialog.getByRole("button", { name: "Close", exact: true }).click();
	await page.getByRole("button", { name: "Assignee" }).click();
	await page.getByRole("option", { name }).click();
	await expect(page.getByRole("button", { name: "Assignee" })).toContainText(
		name,
	);
	await page.getByRole("button", { name: "Create task" }).click();
	await expect(page.getByText("Created through the UI").first()).toBeVisible();

	await page.locator(`[data-task-id="${created.open}"] .task-id-text`).click();
	await expect(panel.getByText(description)).toBeVisible();
	await page
		.locator(`[data-task-id="${created.closeable}"] .task-id-text`)
		.click();
	await expect(
		panel.getByRole("textbox", { name: "Description" }),
	).toBeVisible();

	await panel.getByRole("button", { name: "Close task", exact: true }).click();
	await expect(panel.getByRole("button", { name: "Reopen" })).toBeVisible();
	await panel.getByRole("button", { name: "Reopen" }).click();
	await expect(
		panel.getByRole("button", { name: "Close task", exact: true }),
	).toBeVisible();
});

test("an attachment is uploaded and removed, Escape closes the panel", async ({
	page,
}) => {
	await page.goto(`/tasks/project/${f.project}`);
	await page.waitForLoadState("networkidle");
	await page.locator(`[data-task-id="${created.attachable}"]`).click();
	const panel = page.getByRole("complementary", { name: "Task details" });
	const file = `note-${suffix}.txt`;

	await panel.locator('input[type="file"]').setInputFiles({
		name: file,
		mimeType: "text/plain",
		buffer: Buffer.from("attachment from the ui e2e"),
	});
	await expect(panel.getByText(file)).toBeVisible();
	await panel.getByRole("button", { name: "Remove the attachment" }).click();
	await panel.getByRole("button", { name: "Remove", exact: true }).click();
	await expect(panel.getByText(file)).toHaveCount(0);
	await panel.getByRole("button", { name: "Close task details" }).click();

	await page.locator(`[data-task-id="${created.critical}"]`).click();
	const input = panel.getByRole("combobox", { name: "Tags" });
	await input.click();
	await panel
		.getByRole("listbox", { name: "Tags" })
		.getByRole("option")
		.filter({ hasText: f.tag })
		.click();
	await expect(
		panel.getByRole("button", { name: `Remove ${f.tag}` }),
	).toBeVisible();
	await input.press("Escape");
	await expect(panel).toBeVisible();
	await input.press("Escape");
	await expect(panel).toBeHidden();
});

test("Escape closes panel overlays before the panel", async ({ page }) => {
	await page.goto(`/tasks/project/${f.project}`);
	await page.waitForLoadState("networkidle");
	await page.locator(`[data-task-id="${created.open}"]`).click();
	const panel = page.getByRole("complementary", { name: "Task details" });
	await expect(panel).toBeVisible();

	await panel.getByRole("button", { name: "Task history" }).click();
	const history = panel.getByRole("dialog", { name: "Task history" });
	await expect(history).toBeVisible();
	await page.keyboard.press("Escape");
	await expect(history).toHaveCount(0);
	await expect(panel).toBeVisible();

	await panel.getByRole("button", { name: "Task comments" }).click();
	const comments = panel.getByRole("dialog", { name: "Task comments" });
	await expect(comments).toBeVisible();
	await page.keyboard.press("Escape");
	await expect(comments).toHaveCount(0);
	await expect(panel).toBeVisible();

	await page.keyboard.press("Escape");
	await expect(panel).toBeHidden();
});

test("a task is deleted and restored", async ({ page }) => {
	await page.goto(`/tasks/project/${f.project}`);
	await page.locator(`[data-task-id="${created.deletable}"]`).click();
	const panel = page.getByRole("complementary", { name: "Task details" });

	await panel.getByRole("button", { name: "Delete", exact: true }).click();
	await panel.getByRole("button", { name: "Confirm delete" }).click();
	await expect(
		page.locator(`[data-task-id="${created.deletable}"]`),
	).toHaveCount(0);

	await page.goto(`/deleted/project/${f.project}`);
	await expect(page.getByText("Seeded deletable task").first()).toBeVisible();
	await page.getByRole("button", { name: "Restore task" }).first().click();
	await expect(page.getByText("Seeded deletable task")).toHaveCount(0);

	await page.goto(`/tasks/project/${f.project}`);
	await expect(
		page.locator(`[data-task-id="${created.deletable}"]`),
	).toBeVisible();
});
