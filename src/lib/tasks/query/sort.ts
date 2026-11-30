import type { Body } from "#lib/api/contract.ts";

type ServerSort = NonNullable<Body<"tasks_list">["sort"]>;

export type TaskSortKey = Extract<
	ServerSort,
	| "priority"
	| "status"
	| "number"
	| "created_at"
	| "updated_at"
	| "closed_at"
	| "project"
>;
export type SortOrder = NonNullable<Body<"tasks_list">["order"]>;

export const DEFAULT_SORT_KEY: TaskSortKey = "priority";
export const DEFAULT_SORT_ORDER: SortOrder = "asc";

export function defaultOrderFor(key: TaskSortKey): SortOrder {
	if (key === "priority" || key === "status" || key === "project") {
		return "asc";
	}
	return "desc";
}
