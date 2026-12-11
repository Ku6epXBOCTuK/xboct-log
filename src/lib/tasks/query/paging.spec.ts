import * as fc from "fast-check";
import { describe, expect, it } from "vitest";
import { pageCount, pageItems, pageRange } from "./paging";

describe("pageCount", () => {
	it("reports at least one page", () => {
		expect(pageCount(0, 50)).toBe(1);
		expect(pageCount(1, 50)).toBe(1);
	});

	it("rounds a partial page up", () => {
		expect(pageCount(20, 20)).toBe(1);
		expect(pageCount(21, 20)).toBe(2);
		expect(pageCount(1250, 20)).toBe(63);
	});
});

describe("pageRange", () => {
	it("uses the size actually returned, not the requested page size", () => {
		expect(pageRange(0, 20, 74)).toBe("1–20 of 74");
		expect(pageRange(20, 20, 74)).toBe("21–40 of 74");
		expect(pageRange(0, 50, 74)).toBe("1–50 of 74");
	});
});

describe("pageItems", () => {
	it("lists every page while they fit", () => {
		expect(pageItems(1, 1)).toEqual([1]);
		expect(pageItems(2, 3)).toEqual([1, 2, 3]);
	});

	it("keeps the ends and collapses the middle", () => {
		expect(pageItems(6, 12)).toEqual([1, "gap", 5, 6, 7, "gap", 12]);
	});

	it("drops the gap when only one page hides behind it", () => {
		expect(pageItems(5, 8)).toEqual([1, "gap", 4, 5, 6, 7, 8]);
		expect(pageItems(4, 6)).toEqual([1, 2, 3, 4, 5, 6]);
	});

	it("trims the neighbours at the edges", () => {
		expect(pageItems(1, 12)).toEqual([1, 2, "gap", 12]);
		expect(pageItems(12, 12)).toEqual([1, "gap", 11, 12]);
	});

	it("widens the window with siblings", () => {
		expect(pageItems(6, 12, 2)).toEqual([1, "gap", 4, 5, 6, 7, 8, "gap", 12]);
	});
});

describe("paging invariants", () => {
	it("covers every row with whole pages", () => {
		fc.assert(
			fc.property(
				fc.nat(10_000),
				fc.integer({ min: 1, max: 100 }),
				(total, size) => {
					const count = pageCount(total, size);
					expect(count).toBeGreaterThanOrEqual(1);
					expect(count * size).toBeGreaterThanOrEqual(total);
				},
			),
			{ seed: 1234, numRuns: 100 },
		);
	});

	it("lists sorted unique pages with the ends and at most two gaps", () => {
		fc.assert(
			fc.property(
				fc.integer({ min: 1, max: 200 }),
				fc.integer({ min: 1, max: 200 }),
				fc.integer({ min: 0, max: 3 }),
				(requested, last, siblings) => {
					const items = pageItems(Math.min(requested, last), last, siblings);
					const pages = items.filter((item): item is number => item !== "gap");
					expect(pages).toEqual([...new Set(pages)].sort((a, b) => a - b));
					expect(pages[0]).toBe(1);
					expect(pages.at(-1)).toBe(last);
					expect(pages.every((page) => page >= 1 && page <= last)).toBe(true);
					expect(
						items.filter((item) => item === "gap").length,
					).toBeLessThanOrEqual(2);
				},
			),
			{ seed: 1234, numRuns: 100 },
		);
	});
});
