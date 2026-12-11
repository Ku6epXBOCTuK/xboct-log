import { describe, expect, it } from "vitest";
import { formatProfile, fromShape, Profile, Shape } from "./profile.mjs";

const shape = {
	version: 1,
	min_group: 5,
	facts: [
		{ kind: "rows", table: "tasks", count: 12 },
		{ kind: "rows", table: "projects", count: 2 },
		{
			kind: "domain",
			table: "tasks",
			column: "status",
			values: ["backlog", "open", "done"],
		},
		{
			kind: "value",
			table: "tasks",
			column: "status",
			value: "done",
			count: 7,
		},
		{
			kind: "value",
			table: "tasks",
			column: "status",
			value: "open",
			count: 5,
		},
		{
			kind: "domain",
			table: "tasks",
			column: "priority",
			values: ["low", "high"],
		},
		{
			kind: "value",
			table: "tasks",
			column: "priority",
			value: "high",
			count: 12,
		},
		{
			kind: "buckets",
			table: "tasks",
			column: "title",
			upper_bounds: [20, 100, 500, null],
		},
		{ kind: "length", table: "tasks", column: "title", max: 100, count: 12 },
	],
};

describe("seed profile", () => {
	it("builds a profile from anonymous shape facts", () => {
		expect(Shape.parse(shape).facts).toHaveLength(shape.facts.length);
		const profile = fromShape(shape);
		expect(profile.rows.tasks).toBe(12);
		expect(profile.statuses).toEqual({ backlog: 0, open: 5, done: 7 });
		expect(profile.priorities).toEqual({ low: 0, high: 12 });
		expect(profile.lengths.title).toEqual({ min: 1, max: 80 });
		expect(profile.lengths.description).toEqual({ min: 0, max: 4000 });
		expect(formatProfile(profile)).not.toContain("private");
	});

	it("rejects user values in a profile file", () => {
		const profile = fromShape(shape);
		expect(() =>
			Profile.parse({ ...profile, title: "someone's task" }),
		).toThrow();
	});

	it("keeps totals when a frequency group is suppressed", () => {
		const profile = fromShape(shape);
		const total = Object.values(profile.statuses).reduce(
			(sum, count) => sum + count,
			0,
		);
		expect(total).toBe(profile.rows.tasks);
		expect(profile.statuses.backlog).toBe(0);
	});

	it("spreads a small row count over the code-defined domain", () => {
		const single = {
			...shape,
			facts: [
				...shape.facts,
				{ kind: "rows", table: "documents", count: 1 },
				{
					kind: "domain",
					table: "documents",
					column: "kind",
					values: ["adr", "prd"],
				},
			],
		};
		const profile = fromShape(single);
		expect(profile.documentKinds).toEqual({ adr: 1, prd: 0 });
	});
});
