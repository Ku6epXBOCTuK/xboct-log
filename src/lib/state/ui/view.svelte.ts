import type { PlanStatusFilter } from "#lib/state/plans/types.ts";

export interface PlanView {
	statusFilter: PlanStatusFilter;
	query: string;
	selectedId: string | null;
}

export interface TagView {
	query: string;
}

export interface ActivityView {
	source: string;
	client: string;
	actor: string;
	op: string;
	entity: string;
	from: string;
	to: string;
}

export interface DeletedView {
	query: string;
}

export const DEFAULT_PLAN_VIEW: PlanView = {
	statusFilter: "active",
	query: "",
	selectedId: null,
};

export const DEFAULT_TAG_VIEW: TagView = { query: "" };

export const DEFAULT_ACTIVITY_VIEW: ActivityView = {
	source: "",
	client: "",
	actor: "",
	op: "",
	entity: "",
	from: "",
	to: "",
};

export const DEFAULT_DELETED_VIEW: DeletedView = { query: "" };

export function createViewState<T extends object>(initial: T) {
	const current = $state<T>({ ...initial });

	return {
		current,
		reset() {
			Object.assign(current, initial);
		},
	};
}

export type ViewState<T extends object> = ReturnType<typeof createViewState<T>>;
