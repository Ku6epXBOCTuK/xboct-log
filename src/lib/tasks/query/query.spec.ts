import * as fc from "fast-check";
import { describe, expect, it } from "vitest";
import type { Filters } from "#lib/state/ui/filters.svelte.ts";
import { buildTaskQuery } from "#lib/tasks/query/query.ts";
import { DEFAULT_STATUSES, STATUSES } from "#lib/types.ts";

function filters(overrides: Partial<Filters> = {}): Filters {
	return {
		activeProject: null,
		statuses: [...DEFAULT_STATUSES],
		priority: "all",
		epic: "any",
		scope: "any",
		query: "",
		selectedTags: [],
		sortKey: "updated_at",
		sortOrder: "desc",
		page: 1,
		...overrides,
	} as unknown as Filters;
}

describe("task query", () => {
	it("sends the default status set", () => {
		expect(buildTaskQuery(filters()).status).toEqual([...DEFAULT_STATUSES]);
	});

	it("sends an arbitrary status set as is", () => {
		expect(
			buildTaskQuery(filters({ statuses: ["open", "blocked"] })).status,
		).toEqual(["open", "blocked"]);
	});

	it("sends every status when none is hidden", () => {
		expect(buildTaskQuery(filters({ statuses: [...STATUSES] })).status).toEqual(
			[...STATUSES],
		);
	});

	it("hides tasks from archived projects in the all-projects view", () => {
		expect(buildTaskQuery(filters()).project_archived).toBe(false);
		expect(
			buildTaskQuery(filters({ activeProject: "spa" })).project_archived,
		).toBeUndefined();
	});

	it("splits the search into text, number and id terms", () => {
		const query = buildTaskQuery(filters({ query: 'login "=29" =LOG-42' }));

		expect(query.q).toBe("login");
		expect(query.number_exact).toEqual([29]);
		expect(query.id_exact).toEqual(["LOG-42"]);
	});

	it("keeps words of an empty exact token out of the search", () => {
		const query = buildTaskQuery(filters({ query: "plain words" }));

		expect(query.q).toBe("plain words");
		expect(query.number_exact).toBeUndefined();
		expect(query.id_exact).toBeUndefined();
	});

	it("drops the filters for an exact-only query and scopes numbers to the project prefix", () => {
		const query = buildTaskQuery(
			filters({
				activeProject: "spa",
				statuses: ["open"],
				priority: "high",
				epic: "SPA-1",
				scope: 3,
				selectedTags: ["ui"],
				query: "=29 =30",
			}),
			1,
			"SPA",
		);

		expect(query.id_exact).toEqual(["SPA-29", "SPA-30"]);
		expect(query.number_exact).toBeUndefined();
		expect(query.project_id).toBeUndefined();
		expect(query.project_archived).toBeUndefined();
		expect(query.status).toBeUndefined();
		expect(query.priority).toBeUndefined();
		expect(query.epic_id).toBeUndefined();
		expect(query.has_epic).toBeUndefined();
		expect(query.scope_id).toBeUndefined();
		expect(query.tag).toBeUndefined();
	});

	it("searches a full id across every project even when a project is active", () => {
		const query = buildTaskQuery(
			filters({
				activeProject: "spa",
				statuses: ["open"],
				query: "=LOG-42",
			}),
			1,
			"SPA",
		);

		expect(query.id_exact).toEqual(["LOG-42"]);
		expect(query.project_id).toBeUndefined();
		expect(query.status).toBeUndefined();
	});

	it("keeps exact numbers global when the project prefix is unknown", () => {
		const query = buildTaskQuery(
			filters({ activeProject: "spa", statuses: ["open"], query: "=29" }),
			1,
		);

		expect(query.number_exact).toEqual([29]);
		expect(query.id_exact).toBeUndefined();
		expect(query.project_id).toBeUndefined();
		expect(query.status).toBeUndefined();
	});

	it("keeps the filters when an exact term is mixed with text", () => {
		const query = buildTaskQuery(
			filters({ activeProject: "spa", statuses: ["open"], query: "login =29" }),
			1,
			"SPA",
		);

		expect(query.q).toBe("login");
		expect(query.number_exact).toEqual([29]);
		expect(query.id_exact).toBeUndefined();
		expect(query.project_id).toBe("spa");
		expect(query.status).toEqual(["open"]);
	});
});

describe("task query invariants", () => {
	it("drops every filter for an exact-only number query", () => {
		fc.assert(
			fc.property(
				fc.array(fc.integer({ min: 1, max: 999 }), {
					minLength: 1,
					maxLength: 4,
				}),
				(numbers) => {
					const query = buildTaskQuery(
						filters({
							activeProject: "spa",
							statuses: ["open"],
							priority: "high",
							epic: "SPA-1",
							scope: 3,
							selectedTags: ["ui"],
							query: numbers.map((number) => `=${number}`).join(" "),
						}),
						1,
						"SPA",
					);

					expect(query.id_exact).toEqual(
						numbers.map((number) => `SPA-${number}`),
					);
					expect(query.number_exact).toBeUndefined();
					expect(query.project_id).toBeUndefined();
					expect(query.project_archived).toBeUndefined();
					expect(query.status).toBeUndefined();
					expect(query.priority).toBeUndefined();
					expect(query.epic_id).toBeUndefined();
					expect(query.scope_id).toBeUndefined();
					expect(query.tag).toBeUndefined();
				},
			),
			{ seed: 1234, numRuns: 100 },
		);
	});

	it("uppercases a full exact id and drops the other filters", () => {
		fc.assert(
			fc.property(
				fc.array(fc.stringMatching(/^[a-z][a-z0-9]{0,4}-\d{1,4}$/), {
					minLength: 1,
					maxLength: 4,
				}),
				(ids) => {
					const query = buildTaskQuery(
						filters({
							activeProject: "spa",
							statuses: ["open"],
							query: ids.map((id) => `=${id}`).join(" "),
						}),
						1,
						"SPA",
					);

					expect(query.id_exact).toEqual(ids.map((id) => id.toUpperCase()));
					expect(query.project_id).toBeUndefined();
					expect(query.status).toBeUndefined();
				},
			),
			{ seed: 1234, numRuns: 100 },
		);
	});
});
