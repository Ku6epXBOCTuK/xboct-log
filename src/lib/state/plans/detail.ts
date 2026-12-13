import { untrack } from "svelte";
import { getDocuments, getPlanDocuments } from "#lib/api/plans/documents.ts";
import {
	getPlan,
	listDeletedPlanNotes,
	listPlanItems,
	listPlanNotes,
	type Plan,
	type PlanPatchInput,
	type PlanStatus,
	updatePlan,
} from "#lib/api/plans/plans.ts";
import { getTasks } from "#lib/api/tasks/tasks.ts";
import { dataKey } from "#lib/data/data.svelte.ts";
import type { PlanView, ViewState } from "#lib/state/ui/view.svelte.ts";
import {
	versionedWrite,
	type WriteResult,
} from "#lib/state/versioned-write.ts";
import {
	hiddenPlanFor,
	listedPlan,
	matchesStatusFilter,
	sortPlanIds,
	withCounts,
} from "./helpers.ts";
import type { PlanData, PlanField, PlansState } from "./types.ts";

const ZERO_COUNTS = {
	tasks_count: 0,
	closed_tasks_count: 0,
};

export function createPlanDetail(
	state: PlansState,
	store: PlanData,
	view: ViewState<PlanView>,
	onMutate?: () => void,
) {
	function resetEdit(): void {
		state.fieldEdit = null;
		state.fieldWrite = null;
	}

	function clearDetail(): void {
		view.current.selectedId = null;
		resetEdit();
		state.statusWrite = null;
	}

	async function loadDetail(id: string, force = false): Promise<void> {
		const editAtStart = untrack(() => state.fieldEdit);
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
						listPlanItems({
							plan_id: id,
							limit: 1000,
							unfinished: false,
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
		const id = view.current.selectedId ?? store.listIds.value[0] ?? null;
		return id === null ? undefined : store.plans.get(id);
	}

	async function patchPlan(
		id: string,
		patch: NonNullable<PlanPatchInput["patch"]>,
		version: string,
	): Promise<WriteResult<Plan>> {
		const result = await versionedWrite(
			() =>
				updatePlan({
					plan_id: id,
					patch,
					expected_updated_at: version,
				}),
			() => getPlan({ plan_id: id }),
		);
		if (result.kind === "stale") store.plans.put(listedPlan(result.value));
		return result;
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
		state.statusWrite = null;
		try {
			const result = await patchPlan(id, { status }, version);
			if (result.kind === "ok") {
				const updated = withCounts(result.value, ZERO_COUNTS);
				store.plans.put(updated);
				if (matchesStatusFilter(updated, view.current.statusFilter)) {
					if (!store.listIds.value.includes(id))
						store.listIds.set(
							sortPlanIds([...store.listIds.value, id], store.plans),
						);
					if (state.hiddenPlan?.planId === id) state.hiddenPlan = null;
				} else {
					store.listIds.set(store.listIds.value.filter((item) => item !== id));
					state.hiddenPlan = hiddenPlanFor(updated, view.current.statusFilter);
				}
				onMutate?.();
			} else {
				state.statusWrite = result.kind;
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
		state.fieldWrite = null;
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
			state.fieldWrite = "failed";
			return;
		}
		if (value === plan[edit.field]) {
			resetEdit();
			return;
		}
		state.fieldSaving = true;
		state.fieldWrite = null;
		try {
			const result = await patchPlan(
				plan.id,
				patchFor(edit.field, value),
				edit.version,
			);
			if (result.kind === "ok") {
				resetEdit();
				store.plans.put(withCounts(result.value, ZERO_COUNTS));
				store.listIds.set(sortPlanIds(store.listIds.value, store.plans));
				onMutate?.();
			} else if (result.kind === "stale") {
				state.fieldEdit = { ...edit, version: result.value.updated_at };
				state.fieldWrite = "stale";
			} else {
				state.fieldWrite = "failed";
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
