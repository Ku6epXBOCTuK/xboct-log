import type { ChildrenCounts, EpicSummary } from "#lib/types.ts";

export function childrenCounts(
	values: Partial<ChildrenCounts> = {},
): ChildrenCounts {
	return {
		backlog: 0,
		open: 0,
		"in-progress": 0,
		blocked: 0,
		done: 0,
		cancelled: 0,
		total: 0,
		...values,
	};
}

export function epicSummary(
	values: Partial<EpicSummary> & Pick<EpicSummary, "id">,
): EpicSummary {
	return {
		project_id: "inbox",
		title: values.id,
		status: "open",
		children_counts: childrenCounts(),
		...values,
	};
}
