import { expect, test } from "@playwright/test";
import { createFixture, createPlanWithTask, openPlan } from "./support.ts";

test.describe.configure({ mode: "serial" });

const f = createFixture("docs");
const { suffix, created } = f;

test.beforeAll(async ({ request }) => {
	await f.init(request);
	await f.seedProject(request);
	await f.seedTask(request, "open");
});

test("a document is created, edited, revised and opened from the global page", async ({
	page,
}) => {
	await page.goto(`/documents/project/${f.project}`);
	await expect(page.getByRole("heading", { name: "Documents" })).toBeVisible();
	await page.getByLabel("Document kind").selectOption("adr");
	await page.getByLabel("New document title").fill("UI document");
	await page.getByRole("button", { name: "Create", exact: true }).click();
	created.document = await page
		.locator(".document-link.active .document-key")
		.innerText();
	await expect(
		page.getByRole("heading", { name: /UI document/ }),
	).toBeVisible();

	const editor = page.getByPlaceholder("Document body");
	await editor.fill("first version");
	await page.getByRole("button", { name: "Save", exact: true }).click();
	await editor.fill("second version");
	await page.getByRole("button", { name: "Save", exact: true }).click();
	await expect(
		page.locator("details.revision pre").filter({ hasText: "first version" }),
	).toHaveCount(1);
	await page.getByLabel("Document status").selectOption("accepted");

	await test.step("editing during a save keeps the new text", async () => {
		await page.getByLabel("New document title").fill("UI race document");
		await page.getByRole("button", { name: "Create", exact: true }).click();
		await page
			.locator(".document-link")
			.filter({ hasText: "UI race document" })
			.click();
		await expect(
			page.getByRole("heading", { name: /UI race document/ }),
		).toBeVisible();
		await page
			.locator(".detail")
			.getByRole("button", { name: "Edit", exact: true })
			.click();

		const raceEditor = page.getByPlaceholder("Document body");
		const save = page.getByRole("button", { name: "Save", exact: true });
		await raceEditor.fill("first version");
		await page.route("**/api/documents_update", async (route) => {
			await new Promise((resolve) => setTimeout(resolve, 400));
			await route.continue();
		});
		await save.click();
		await expect(save).toBeDisabled();
		await raceEditor.fill("second version");
		await expect(save).toBeEnabled();
		await save.click();
		await expect(
			page.locator("details.revision pre").filter({ hasText: "first version" }),
		).toHaveCount(1);
		await expect(raceEditor).toHaveValue("second version");
		await page.unroute("**/api/documents_update");
	});

	await test.step("the document opens from the global page", async () => {
		await page.goto("/plans");
		await page.getByTestId("nav-mode-toggle").click();
		await page.getByTestId("nav-item-documents").click();
		await expect(page).toHaveURL("/documents");
		await expect(
			page.getByRole("heading", { name: "Documents" }),
		).toBeVisible();
		await expect(
			page.locator("ul.document-list li").filter({ hasText: created.document }),
		).toBeVisible();
	});
});

test("plan notes and a document link are kept, opened and unlinked", async ({
	page,
}) => {
	const name = `UI Notes ${suffix}`;
	await createPlanWithTask(page, name, created.open);
	await page.keyboard.press("Escape");

	await page.getByRole("button", { name: "Add a note" }).click();
	await page
		.getByLabel(`Note for ${created.open}`)
		.fill("check before release");
	await page.getByRole("button", { name: "Add note" }).click();
	await expect(page.getByText("check before release")).toBeVisible();

	await page
		.locator(".note")
		.filter({ hasText: "check before release" })
		.getByRole("button", { name: "Edit" })
		.click();
	await page.getByLabel("Edit note").fill("checked after release");
	await page.getByRole("button", { name: "Save", exact: true }).click();
	await expect(page.getByText("checked after release")).toBeVisible();

	const editedNote = page
		.locator(".note")
		.filter({ hasText: "checked after release" });
	await editedNote.getByRole("button", { name: "History" }).click();
	await expect(
		page
			.locator(".note-history pre")
			.filter({ hasText: "check before release" }),
	).toBeVisible();

	await editedNote.getByRole("button", { name: "Delete" }).click();
	const deletedNote = page
		.locator(".note-deleted")
		.filter({ hasText: "checked after release" });
	await expect(deletedNote).toBeVisible();
	await deletedNote.getByRole("button", { name: "Restore" }).click();
	await expect(
		page.locator(".note").filter({ hasText: "checked after release" }),
	).toBeVisible();

	await page.getByRole("button", { name: "Document to link" }).click();
	await page
		.getByRole("option")
		.filter({ hasText: "UI document" })
		.first()
		.click();
	const documentCard = page
		.getByTestId("plan-document")
		.filter({ hasText: "UI document" });
	await expect(documentCard).toBeVisible();
	await expect(documentCard.getByRole("link")).toHaveAttribute(
		"href",
		/\/documents\/project\/[^/]+\/[^/]+/,
	);
	await documentCard.getByRole("link").click();
	await expect(page).toHaveURL(/\/documents\/project\/[^/]+\/[^/]+/);
	await expect(page.locator(".detail-head")).toContainText("UI document");

	await openPlan(page, name);
	const linked = page.getByTestId("plan-document");
	await expect(linked).toHaveCount(1);
	await linked.getByRole("button", { name: "Unlink" }).click();
	await expect(linked).toHaveCount(0);
	await expect(
		page.getByText("No documents linked to this plan"),
	).toBeVisible();
});
