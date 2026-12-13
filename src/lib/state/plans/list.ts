import type { PlanStatus } from "#lib/api/plans/plans.ts";
import {
	createPlan,
	deletePlan,
	getPlan,
	getPlans,
	restorePlan,
} from "#lib/api/plans/plans.ts";
import { dataKey } from "#lib/data/data.svelte.ts";
import type { PlanView, ViewState } from "#lib/state/ui/view.svelte.ts";
import {
	FILTER_STATUSES,
	hiddenPlanFor,
	listedPlan,
	matchesStatusFilter,
	sortPlanIds,
	withCounts,
} from "./helpers.ts";
import type { PlanData, PlanStatusFilter, PlansState } from "./types.ts";

const ZERO_COUNTS = {
	tasks_count: 0,
	closed_tasks_count: 0,
};

export function createPlanList(
	state: PlansState,
	store: PlanData,
	view: ViewState<PlanView>,
	deps: {
		clearDetail: () => void;
		onMutate?: () => void;
	},
) {
	function activeId(): string | null {
		return view.current.selectedId ?? store.listIds.value[0] ?? null;
	}

	function keepSelectionVisible(): void {
		const selected = view.current.selectedId;
		if (selected !== null && store.plans.get(selected) !== undefined) return;
		const next = store.listIds.value[0] ?? null;
		if (next === selected) return;
		view.current.selectedId = next;
		if (next === null) deps.clearDetail();
	}

	function sorted(ids: string[]): string[] {
		return sortPlanIds(ids, store.plans);
	}

	function insert(id: string): void {
		if (store.listIds.value.includes(id)) return;
		store.listIds.set(sorted([...store.listIds.value, id]));
	}

	async function reloadPlans(
		status: PlanStatusFilter,
		query: string,
	): Promise<void> {
		const q = query.trim();
		try {
			await store.data.load(
				dataKey("plans", "list"),
				() =>
					getPlans({
						status: FILTER_STATUSES[status],
						q: q === "" ? undefined : q,
					}),
				(items) => {
					for (const item of items) store.plans.put(item);
					store.listIds.set(items.map((item) => item.id));
				},
				true,
			);
			state.failed = false;
		} catch {
			state.failed = true;
		}
		state.loaded = true;
		keepSelectionVisible();
	}

	async function reloadDeletedPlans(): Promise<void> {
		try {
			await store.data.load(
				dataKey("plans", "deleted"),
				() => getPlans({ deleted_only: true }),
				(items) => {
					for (const item of items) store.deleted.put(item);
					store.deletedIds.set(items.map((item) => item.id));
				},
				true,
			);
			state.deletedFailed = false;
		} catch {
			state.deletedFailed = true;
		}
		state.deletedLoaded = true;
	}

	async function setShowDeleted(value: boolean): Promise<void> {
		state.showDeleted = value;
		if (value) await reloadDeletedPlans();
	}

	async function deleteActive(): Promise<void> {
		const id = activeId();
		if (id === null || state.deleting) return;
		state.deleting = true;
		state.deleteFailed = false;
		try {
			const deleted = await deletePlan({ plan_id: id });
			store.plans.remove(deleted.id);
			store.deleted.put(deleted);
			store.deletedIds.set(
				sortedDeleted([...store.deletedIds.value, deleted.id]),
			);
			store.listIds.set(
				store.listIds.value.filter((item) => item !== deleted.id),
			);
			if (view.current.selectedId === deleted.id)
				view.current.selectedId = null;
			deps.onMutate?.();
		} catch {
			state.deleteFailed = true;
		} finally {
			state.deleting = false;
		}
	}

	function sortedDeleted(ids: string[]): string[] {
		return [...ids].sort((left, right) => {
			const a = store.deleted.get(left);
			const b = store.deleted.get(right);
			if (a === undefined || b === undefined) return left.localeCompare(right);
			return a.name.localeCompare(b.name);
		});
	}

	async function restore(id: string): Promise<void> {
		if (state.restoringId !== null) return;
		state.restoringId = id;
		state.restoreFailed = false;
		try {
			const restored = await restorePlan({ plan_id: id });
			store.deleted.remove(id);
			store.deletedIds.set(
				store.deletedIds.value.filter((item) => item !== restored.id),
			);
			const plan = withCounts(restored, ZERO_COUNTS);
			store.plans.put(plan);
			if (matchesStatusFilter(plan, view.current.statusFilter)) {
				insert(plan.id);
				if (state.hiddenPlan?.planId === plan.id) state.hiddenPlan = null;
			} else {
				state.hiddenPlan = hiddenPlanFor(plan, view.current.statusFilter);
			}
			deps.onMutate?.();
		} catch {
			state.restoreFailed = true;
		} finally {
			state.restoringId = null;
		}
	}

	async function setStatusFilter(filter: PlanStatusFilter): Promise<void> {
		view.current.statusFilter = filter;
		if (state.hiddenPlan?.group === filter) state.hiddenPlan = null;
		await reloadPlans(filter, view.current.query);
	}

	async function setQuery(value: string): Promise<void> {
		view.current.query = value;
		await reloadPlans(view.current.statusFilter, value);
	}

	async function create(name: string, status: PlanStatus): Promise<boolean> {
		const trimmed = name.trim();
		if (trimmed === "") return false;
		state.creating = true;
		try {
			const plan = await createPlan({ name: trimmed, status });
			state.createFailed = false;
			const listed = withCounts(plan, ZERO_COUNTS);
			store.plans.put(listed);
			if (matchesStatusFilter(listed, view.current.statusFilter)) {
				insert(listed.id);
				state.hiddenPlan = null;
			} else {
				state.hiddenPlan = hiddenPlanFor(listed, view.current.statusFilter);
			}
			view.current.selectedId = plan.id;
			deps.onMutate?.();
			return true;
		} catch {
			state.createFailed = true;
			return false;
		} finally {
			state.creating = false;
		}
	}

	async function open(id: string): Promise<boolean> {
		const trimmed = id.trim();
		if (trimmed === "") return false;
		try {
			const plan = await getPlan({ plan_id: trimmed });
			state.openFailed = false;
			const listed = listedPlan(plan);
			store.plans.put(listed);
			if (matchesStatusFilter(listed, view.current.statusFilter)) {
				insert(listed.id);
				state.hiddenPlan = null;
			} else {
				state.hiddenPlan = hiddenPlanFor(listed, view.current.statusFilter);
			}
			view.current.selectedId = plan.id;
			deps.onMutate?.();
			return true;
		} catch {
			state.openFailed = true;
			return false;
		}
	}

	return {
		reloadPlans,
		reloadDeletedPlans,
		setShowDeleted,
		deleteActive,
		restore,
		setStatusFilter,
		setQuery,
		create,
		open,
	};
}
