import { getDocuments, getPlanDocuments } from "#lib/api/plans/documents.ts";
import {
	getPlan,
	listDeletedPlanNotes,
	listPlanNotes,
	type Plan,
	type PlanPatchInput,
	type PlanStatus,
	updatePlan,
} from "#lib/api/plans/plans.ts";
import { isStaleWrite } from "#lib/api/system/client.ts";
import { getTasks } from "#lib/api/tasks/tasks.ts";
import { dataKey } from "#lib/data/data.svelte.ts";
import { listedPlan, withCounts } from "./helpers.ts";
import type { PlanData, PlanField, PlansState } from "./types.ts";

const ZERO_COUNTS = {
	tasks_count: 0,
	epics_count: 0,
	closed_tasks_count: 0,
};

type PatchResult =
	| { kind: "ok"; plan: Plan }
	| { kind: "stale"; plan: Plan }
	| { kind: "failed" };

export function createPlanDetail(
	state: PlansState,
	store: PlanData,
	onMutate?: () => void,
) {
	function resetEdit(): void {
		state.fieldEdit = null;
		state.fieldFailed = false;
		state.fieldConflict = false;
	}

	function clearDetail(): void {
		state.selectedId = null;
		resetEdit();
		state.statusFailed = false;
		state.statusConflict = false;
	}

	async function loadDetail(id: string, force = false): Promise<void> {
		const editAtStart = state.fieldEdit;
		try {
			await Promise.all([
				store.data.load(
					dataKey("plans", "record", id),
					() => getPlan({ plan_id: id }),
					(plan) => store.plans.put(listedPlan(plan)),
					force,
				),
				store.data.load(
					dataKey("detail", "items", id),
					() =>
						getTasks({
							plan_id: id,
							sort: "plan_position",
							limit: 1000,
							unfinished: false,
							include_deleted: true,
						}),
					(page) => store.items.set(page.items),
					force,
				),
				store.data.load(
					dataKey("detail", "candidates", id),
					() => getTasks({ limit: 1000 }),
					(page) => store.candidates.set(page.items),
					force,
				),
				store.data.load(
					dataKey("detail", "documents", id),
					() => getPlanDocuments({ plan_id: id }),
					(linked) => store.planDocuments.set(linked),
					force,
				),
				store.data.load(
					dataKey("detail", "all-documents"),
					() => getDocuments({}),
					(docs) => store.allDocuments.set(docs),
					force,
				),
				store.data.load(
					dataKey("detail", "notes", id),
					() => listPlanNotes({ plan_id: id }),
					(notes) => store.notes.set(notes),
					force,
				),
				store.data.load(
					dataKey("detail", "deleted-notes", id),
					() => listDeletedPlanNotes({ plan_id: id }),
					(notes) => store.deletedNotes.set(notes),
					force,
				),
			]);
			if (
				state.fieldEdit === editAtStart &&
				editAtStart !== null &&
				editAtStart.planId !== id
			)
				resetEdit();
			state.failed = false;
		} catch {
			state.failed = true;
		}
	}

	function activePlan() {
		const id = state.selectedId ?? store.listIds.value[0] ?? null;
		return id === null ? undefined : store.plans.get(id);
	}

	async function patchPlan(
		id: string,
		patch: NonNullable<PlanPatchInput["patch"]>,
		version: string,
	): Promise<PatchResult> {
		try {
			const plan = await updatePlan({
				plan_id: id,
				patch,
				expected_updated_at: version,
			});
			return { kind: "ok", plan };
		} catch (error) {
			if (!isStaleWrite(error)) return { kind: "failed" };
			try {
				const fresh = await getPlan({ plan_id: id });
				store.plans.put(listedPlan(fresh));
				return { kind: "stale", plan: fresh };
			} catch {
				return { kind: "failed" };
			}
		}
	}

	async function changeStatus(
		status: PlanStatus,
		version: string,
	): Promise<void> {
		const current = activePlan();
		if (
			current === undefined ||
			state.statusSaving ||
			current.status === status
		)
			return;
		const id = current.id;
		state.statusSaving = true;
		state.statusFailed = false;
		state.statusConflict = false;
		try {
			const result = await patchPlan(id, { status }, version);
			if (result.kind === "ok") {
				store.plans.put(withCounts(result.plan, ZERO_COUNTS));
				onMutate?.();
			} else if (result.kind === "stale") {
				state.statusConflict = true;
			} else {
				state.statusFailed = true;
			}
		} finally {
			state.statusSaving = false;
		}
	}

	function patchFor(
		field: PlanField,
		value: string,
	): NonNullable<PlanPatchInput["patch"]> {
		switch (field) {
			case "key":
				return { key: value };
			case "name":
				return { name: value };
			case "description":
				return { description: value };
		}
	}

	function startEdit(field: PlanField): void {
		const plan = activePlan();
		if (plan === undefined || state.fieldSaving) return;
		state.fieldEdit = {
			planId: plan.id,
			field,
			draft: plan[field],
			version: plan.updated_at,
		};
		state.fieldFailed = false;
		state.fieldConflict = false;
	}

	function cancelEdit(): void {
		if (state.fieldSaving) return;
		resetEdit();
	}

	async function saveEdit(): Promise<void> {
		const edit = state.fieldEdit;
		const plan = activePlan();
		if (
			edit === null ||
			plan === undefined ||
			edit.planId !== plan.id ||
			state.fieldSaving
		)
			return;
		const value = edit.draft.trim();
		if (edit.field !== "description" && value === "") {
			state.fieldFailed = true;
			return;
		}
		if (value === plan[edit.field]) {
			resetEdit();
			return;
		}
		state.fieldSaving = true;
		state.fieldFailed = false;
		state.fieldConflict = false;
		try {
			const result = await patchPlan(
				plan.id,
				patchFor(edit.field, value),
				edit.version,
			);
			if (result.kind === "ok") {
				resetEdit();
				store.plans.put(withCounts(result.plan, ZERO_COUNTS));
				onMutate?.();
			} else if (result.kind === "stale") {
				state.fieldEdit = { ...edit, version: result.plan.updated_at };
				state.fieldConflict = true;
			} else {
				state.fieldFailed = true;
			}
		} finally {
			state.fieldSaving = false;
		}
	}

	return {
		clearDetail,
		loadDetail,
		changeStatus,
		startEdit,
		cancelEdit,
		saveEdit,
	};
}
