import { expect, test } from "@playwright/test";
import { createFixture } from "./support.ts";

test.describe.configure({ mode: "serial" });

const f = createFixture("contract");

test.beforeAll(async ({ request }) => {
	await f.seed(request);
	f.created.epic = (
		await f.callTool<{ id: string }>(request, "tasks_create", {
			project_id: f.project,
			title: "Seeded epic task",
			status: "open",
			is_epic: true,
		})
	).id;
	await f.callTool(request, "tasks_update", {
		task_id: f.created.open,
		patch: { epic_id: f.created.epic },
	});
});

test("ui-kit contract keeps computed styles for key surfaces", async ({
	page,
}) => {
	await page.goto(`/tasks/project/${f.project}`);
	await page
		.getByRole("row", { name: /Seeded open task/ })
		.first()
		.click();

	const trigger = page
		.locator('[data-ui="select"][data-variant="field"] [data-part="trigger"]')
		.first();
	await expect(trigger).toBeVisible();
	const triggerStyles = await trigger.evaluate((node) => {
		const style = getComputedStyle(node);
		return {
			display: style.display,
			borderStyle: style.borderStyle,
			borderWidth: style.borderWidth,
		};
	});
	expect(triggerStyles.display).toBe("inline-flex");
	expect(triggerStyles.borderStyle).toBe("solid");
	expect(Number.parseFloat(triggerStyles.borderWidth)).toBeGreaterThan(0);

	const epic = page.locator('[data-badge="epic"]').first();
	await expect(epic).toBeVisible();
	const epicBg = await epic
		.locator('[data-ui="info-popover"] > button')
		.evaluate((node) => getComputedStyle(node).backgroundImage);
	expect(epicBg).toContain("linear-gradient");

	const search = page.getByLabel("Search tasks");
	await expect(search).toBeVisible();
	const searchStyles = await search.evaluate((node) => {
		const input = node as HTMLInputElement;
		const root = input.closest('[data-ui="input"]');
		const start = root?.querySelector(".ui-input-affix");
		const startStyle = start ? getComputedStyle(start) : null;
		const rootStyle = root ? getComputedStyle(root) : null;
		return {
			hasStart: Boolean(start),
			rootDisplay: rootStyle?.display ?? "",
			iconColor: startStyle?.color ?? "",
		};
	});
	expect(searchStyles.hasStart).toBe(true);
	expect(searchStyles.rootDisplay).toBe("flex");
	expect(searchStyles.iconColor).not.toBe("");
});
