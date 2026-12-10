import type { Body } from "#lib/api/contract.ts";
import type { components } from "#lib/api/schema.d.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";
import { requireTasks } from "#lib/api/system/guards.ts";

export type PlanWithCounts = components["schemas"]["PlanWithCounts"];
export type Plan = Omit<PlanWithCounts, "tasks_count" | "closed_tasks_count">;
export type PlanStatus = components["schemas"]["PlanStatus"];
export type PlanPatchInput = Body<"plans_update">;
export type PlanItem = components["schemas"]["PlanItem"];
export type PlanNote = components["schemas"]["PlanNote"];
export type TextRevision = components["schemas"]["TextRevision"];

export async function getPlans(input: Body<"plans_list"> = {}) {
	return unwrap(await client.POST(apiPath("plans_list"), { body: input }))
		.items;
}

export async function getPlan(input: Body<"plans_get">) {
	return unwrap(await client.POST(apiPath("plans_get"), { body: input }));
}

export async function createPlan(input: Body<"plans_create">) {
	return unwrap(await client.POST(apiPath("plans_create"), { body: input }));
}

export async function updatePlan(input: Body<"plans_update">) {
	return unwrap(await client.POST(apiPath("plans_update"), { body: input }));
}

export async function deletePlan(input: Body<"plans_delete">) {
	return unwrap(await client.POST(apiPath("plans_delete"), { body: input }));
}

export async function restorePlan(input: Body<"plans_restore">) {
	return unwrap(await client.POST(apiPath("plans_restore"), { body: input }));
}

export async function addPlanItems(input: Body<"plans_items_add">) {
	return unwrap(await client.POST(apiPath("plans_items_add"), { body: input }))
		.items;
}

export async function listPlanItems(input: Body<"plans_items_list">) {
	const page = unwrap(
		await client.POST(apiPath("plans_items_list"), { body: input }),
	);
	return { ...page, items: requireTasks(page.items, "plans_items_list") };
}

export async function removePlanItem(input: Body<"plans_items_remove">) {
	return unwrap(
		await client.POST(apiPath("plans_items_remove"), { body: input }),
	);
}

export async function reorderPlanItems(input: Body<"plans_reorder">) {
	return unwrap(await client.POST(apiPath("plans_reorder"), { body: input }))
		.items;
}

export async function listPlanNotes(input: Body<"plans_notes_list">) {
	return unwrap(await client.POST(apiPath("plans_notes_list"), { body: input }))
		.items;
}

export async function addPlanNote(input: Body<"plans_notes_add">) {
	return unwrap(await client.POST(apiPath("plans_notes_add"), { body: input }));
}

export async function editPlanNote(input: Body<"plans_notes_edit">) {
	return unwrap(
		await client.POST(apiPath("plans_notes_edit"), { body: input }),
	);
}

export async function deletePlanNote(input: Body<"plans_notes_delete">) {
	return unwrap(
		await client.POST(apiPath("plans_notes_delete"), { body: input }),
	);
}

export async function listDeletedPlanNotes(
	input: Body<"plans_notes_deleted_list">,
) {
	return unwrap(
		await client.POST(apiPath("plans_notes_deleted_list"), { body: input }),
	).items;
}

export async function restorePlanNote(input: Body<"plans_notes_restore">) {
	return unwrap(
		await client.POST(apiPath("plans_notes_restore"), { body: input }),
	);
}

export async function listPlanNoteRevisions(
	input: Body<"plans_notes_revisions_list">,
) {
	return unwrap(
		await client.POST(apiPath("plans_notes_revisions_list"), { body: input }),
	).items;
}
