import type { ChildrenCounts, EpicSummary } from "#lib/types.ts";

export interface EpicProgress {
	closed: number;
	total: number;
}

export function epicProgress(
	counts: ChildrenCounts | null | undefined,
): EpicProgress | null {
	if (counts === undefined || counts === null) return null;

	return {
		closed: counts.done + counts.cancelled,
		total: counts.total,
	};
}

export function openChildren(epic: EpicSummary): number {
	const progress = epicProgress(epic.children_counts);
	if (progress === null) return 0;
	return progress.total - progress.closed;
}
