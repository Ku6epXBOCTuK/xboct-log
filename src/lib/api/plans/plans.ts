import type { components } from "#lib/api/schema.d.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";
import { requireTasks } from "#lib/api/system/guards.ts";
import type { TaskPage } from "#lib/api/tasks/tasks.ts";

export type PlanWithCounts = components["schemas"]["PlanWithCounts"];
export type Plan = Omit<PlanWithCounts, "tasks_count" | "closed_tasks_count">;
export type PlanStatus = components["schemas"]["PlanStatus"];
export type PlanItem = components["schemas"]["PlanItem"];
export type PlanNote = components["schemas"]["PlanNote"];
export type TextRevision = components["schemas"]["TextRevision"];

export interface NewPlanInput {
	name: string;
	description?: string | null;
	status?: PlanStatus | null;
}

export interface PlanPatchInput {
	plan_id: string;
	patch?: {
		key?: string;
		name?: string;
		description?: string;
		status?: PlanStatus;
	};
	expected_updated_at?: string | null;
}

export interface PlanItemInput {
	plan_id: string;
	task_id: string;
}

export interface PlanItemsInput {
	plan_id: string;
	task_ids: string[];
}

export interface PlanListInput {
	include_deleted?: boolean;
	deleted_only?: boolean;
	status?: PlanStatus | PlanStatus[];
	q?: string;
}

export async function getPlans(
	input: PlanListInput = {},
): Promise<PlanWithCounts[]> {
	const answer = await client.POST(apiPath("plans_list"), { body: input });
	return unwrap(answer).items;
}

export async function getPlan(input: {
	plan_id: string;
}): Promise<PlanWithCounts> {
	return unwrap(await client.POST(apiPath("plans_get"), { body: input }));
}

export async function createPlan(input: NewPlanInput): Promise<Plan> {
	return unwrap(await client.POST(apiPath("plans_create"), { body: input }));
}

export async function updatePlan(input: PlanPatchInput): Promise<Plan> {
	return unwrap(await client.POST(apiPath("plans_update"), { body: input }));
}

export async function deletePlan(input: { plan_id: string }): Promise<Plan> {
	return unwrap(await client.POST(apiPath("plans_delete"), { body: input }));
}

export async function restorePlan(input: { plan_id: string }): Promise<Plan> {
	return unwrap(await client.POST(apiPath("plans_restore"), { body: input }));
}

export async function addPlanItems(input: PlanItemsInput): Promise<PlanItem[]> {
	const answer = await client.POST(apiPath("plans_items_add"), { body: input });
	return unwrap(answer).items;
}

export async function listPlanItems(input: {
	plan_id: string;
	unfinished?: boolean;
	include_epics?: boolean;
	limit?: number;
	offset?: number;
}): Promise<TaskPage> {
	const page = unwrap(
		await client.POST(apiPath("plans_items_list"), { body: input }),
	);
	return { ...page, items: requireTasks(page.items, "plans_items_list") };
}

export async function removePlanItem(
	input: PlanItemInput,
): Promise<PlanItem | null> {
	return unwrap(
		await client.POST(apiPath("plans_items_remove"), { body: input }),
	);
}

export async function reorderPlanItems(input: {
	plan_id: string;
	task_ids: string[];
}): Promise<PlanItem[]> {
	const answer = await client.POST(apiPath("plans_reorder"), { body: input });
	return unwrap(answer).items;
}

export async function listPlanNotes(input: {
	plan_id: string;
}): Promise<PlanNote[]> {
	const answer = await client.POST(apiPath("plans_notes_list"), {
		body: input,
	});
	return unwrap(answer).items;
}

export async function addPlanNote(input: {
	plan_id: string;
	task_id: string;
	body: string;
}): Promise<PlanNote> {
	return unwrap(await client.POST(apiPath("plans_notes_add"), { body: input }));
}

export async function editPlanNote(input: {
	note_id: string;
	body: string;
	expected_edited_at?: string | null;
}): Promise<PlanNote> {
	return unwrap(
		await client.POST(apiPath("plans_notes_edit"), { body: input }),
	);
}

export async function deletePlanNote(input: {
	note_id: string;
}): Promise<PlanNote> {
	return unwrap(
		await client.POST(apiPath("plans_notes_delete"), { body: input }),
	);
}

export async function listDeletedPlanNotes(input: {
	plan_id: string;
}): Promise<PlanNote[]> {
	const answer = await client.POST(apiPath("plans_notes_deleted_list"), {
		body: input,
	});
	return unwrap(answer).items;
}

export async function restorePlanNote(input: {
	note_id: string;
}): Promise<PlanNote> {
	return unwrap(
		await client.POST(apiPath("plans_notes_restore"), { body: input }),
	);
}

export async function listPlanNoteRevisions(input: {
	note_id: string;
}): Promise<TextRevision[]> {
	const answer = await client.POST(apiPath("plans_notes_revisions_list"), {
		body: input,
	});
	return unwrap(answer).items;
}
