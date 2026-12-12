import { describe, expect, it } from "vitest";
import {
	childrenCounts,
	epicSummary,
} from "#lib/tasks/progress/children-counts.fixture.ts";
import {
	epicProgress,
	openChildren,
} from "#lib/tasks/progress/epic-progress.ts";
import type { ChildrenCounts, EpicSummary } from "#lib/types.ts";

function epic(counts?: ChildrenCounts): EpicSummary {
	return epicSummary({
		id: "E-1",
		children_counts: counts ?? childrenCounts(),
	});
}

describe("epicProgress", () => {
	it("returns null without server counts", () => {
		expect(epicProgress(undefined)).toBeNull();
		expect(epicProgress(null)).toBeNull();
	});

	it("counts cancelled children as closed", () => {
		expect(
			epicProgress(
				childrenCounts({ done: 3, cancelled: 1, open: 2, total: 6 }),
			),
		).toEqual({ closed: 4, total: 6 });
	});

	it("uses the server total even when it is zero", () => {
		expect(epicProgress(childrenCounts())).toEqual({ closed: 0, total: 0 });
	});
});

describe("openChildren", () => {
	it("subtracts closed children from the server total", () => {
		expect(
			openChildren(epic(childrenCounts({ done: 4, cancelled: 1, total: 5 }))),
		).toBe(0);
		expect(openChildren(epic(childrenCounts({ done: 2, total: 5 })))).toBe(3);
	});

	it("returns zero without server counts", () => {
		expect(openChildren(epic())).toBe(0);
	});
});
