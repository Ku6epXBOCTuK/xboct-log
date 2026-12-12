import { describe, expect, it } from "vitest";
import {
	childrenCounts,
	epicSummary,
} from "#lib/tasks/progress/children-counts.fixture.ts";
import type { Project, Scope, Task } from "#lib/types.ts";
import {
	advancedFilledCount,
	draftHasContent,
	epicsForProject,
	fitDraftToProjects,
	siblingEpics,
	type TaskFieldValues,
} from "./fields";

function task(overrides: Partial<Task>): Task {
	return {
		attachments_count: 0,
		blocked_by: [],
		blocks: [],
		relates_to: [],
		duplicates: [],
		duplicated_by: [],
		plan_ids: [],
		id: "X-1",
		project_id: "inbox",
		number: 1,
		title: "task",
		description: "",
		status: "open",
		priority: "medium",
		is_epic: true,
		epic_id: null,
		scope_id: null,
		estimate: null,
		assignee: null,
		due_at: null,
		tags: [],
		created_at: "2026-01-01T00:00:00.000Z",
		updated_at: "2026-01-01T00:00:00.000Z",
		closed_at: null,
		closed_reason: null,
		blocked_reason: null,
		deleted_at: null,
		...overrides,
	};
}

describe("advancedFilledCount", () => {
	it("counts the filled advanced fields", () => {
		expect(
			advancedFilledCount({
				project_id: "inbox",
				priority: "medium",
				is_epic: false,
				epic_id: null,
				scope_id: null,
				tags: [],
				estimate: "M",
				assignee: "Ada",
				due_at: "2026-10-30",
				description: "",
				code_path: "src/tasks/model.rs",
				code_symbol: "TaskField::as_str",
			}),
		).toBe(5);
	});
});

describe("epicsForProject", () => {
	it("keeps open and in-progress epics of the project", () => {
		const epics = [
			epicSummary({ id: "E-1", status: "open" }),
			epicSummary({ id: "E-2", status: "in-progress" }),
			epicSummary({ id: "E-3", status: "blocked" }),
		];

		const options = epicsForProject(epics, "inbox");

		expect(options.map((epic) => epic.id)).toEqual(["E-1", "E-2", "E-3"]);
	});

	it("drops closed epics", () => {
		const epics = [
			epicSummary({ id: "E-1", status: "open" }),
			epicSummary({ id: "E-2", status: "done" }),
			epicSummary({ id: "E-3", status: "cancelled" }),
		];

		const options = epicsForProject(epics, "inbox");

		expect(options.map((epic) => epic.id)).toEqual(["E-1"]);
	});

	it("keeps a closed epic whose children are still open", () => {
		const epics = [
			epicSummary({
				id: "E-1",
				status: "done",
				children_counts: childrenCounts({ open: 2, done: 1, total: 3 }),
			}),
			epicSummary({
				id: "E-2",
				status: "cancelled",
				children_counts: childrenCounts({ open: 1, cancelled: 1, total: 2 }),
			}),
		];

		const options = epicsForProject(epics, "inbox");

		expect(options.map((epic) => epic.id)).toEqual(["E-1", "E-2"]);
	});

	it("drops a closed epic whose children are all closed", () => {
		const epics = [
			epicSummary({
				id: "E-1",
				status: "done",
				children_counts: childrenCounts({ done: 2, cancelled: 1, total: 3 }),
			}),
		];

		const options = epicsForProject(epics, "inbox");

		expect(options).toEqual([]);
	});

	it("drops epics from other projects", () => {
		const epics = [
			epicSummary({ id: "E-1", project_id: "inbox" }),
			epicSummary({ id: "E-2", project_id: "other" }),
		];

		const options = epicsForProject(epics, "inbox");

		expect(options.map((epic) => epic.id)).toEqual(["E-1"]);
	});

	it("keeps the already assigned epic even when it is closed", () => {
		const epics = [
			epicSummary({ id: "E-1", status: "open" }),
			epicSummary({ id: "E-2", status: "done" }),
		];

		const options = epicsForProject(epics, "inbox", "E-2");

		expect(options.map((epic) => epic.id)).toEqual(["E-1", "E-2"]);
	});
});

describe("siblingEpics", () => {
	it("drops the selected task itself", () => {
		const epics = [epicSummary({ id: "E-1" }), epicSummary({ id: "E-2" })];

		const options = siblingEpics(epics, task({ id: "E-1" }));

		expect(options.map((epic) => epic.id)).toEqual(["E-2"]);
	});

	it("hides closed epics but keeps the current assignment", () => {
		const epics = [
			epicSummary({ id: "E-1", status: "done" }),
			epicSummary({ id: "E-2", status: "open" }),
			epicSummary({ id: "E-3", status: "cancelled" }),
		];

		const options = siblingEpics(epics, task({ id: "T-1", epic_id: "E-3" }));

		expect(options.map((epic) => epic.id)).toEqual(["E-2", "E-3"]);
	});

	it("returns nothing when no task is selected", () => {
		expect(siblingEpics([epicSummary({ id: "E-1" })], null)).toEqual([]);
	});
});

function values(overrides: Partial<Task>): TaskFieldValues {
	return {
		project_id: "inbox",
		priority: "medium",
		is_epic: false,
		epic_id: null,
		scope_id: null,
		tags: [],
		estimate: null,
		assignee: null,
		due_at: null,
		description: "",
		...overrides,
	};
}

function project(id: string): Project {
	return {
		id,
		slug: id,
		name: id,
		prefix: id.toUpperCase(),
		repo: null,
		created_at: "2026-01-01T00:00:00.000Z",
		archived_at: null,
	};
}

function scope(id: number, projectId: string): Scope {
	return {
		id,
		project_id: projectId,
		name: `scope ${id}`,
		created_at: "2026-01-01T00:00:00.000Z",
	};
}

describe("draftHasContent", () => {
	it("is empty without a title, description and tags", () => {
		expect(draftHasContent(values({}), "  ")).toBe(false);
	});

	it("is filled by any of the tracked fields", () => {
		expect(draftHasContent(values({}), "title")).toBe(true);
		expect(draftHasContent(values({ description: "text" }), "")).toBe(true);
		expect(draftHasContent(values({ tags: ["ui"] }), "")).toBe(true);
		expect(draftHasContent(values({ estimate: "M" }), "")).toBe(true);
	});

	it("is filled by a link without any other content", () => {
		expect(
			draftHasContent(values({}), "", {
				blocked_by: ["LOG-1"],
				blocks: [],
				relates_to: [],
				duplicates: [],
				duplicated_by: [],
			}),
		).toBe(true);
	});
});

describe("fitDraftToProjects", () => {
	const projects = [project("inbox"), project("other")];
	const epics = [
		epicSummary({ id: "E-1", project_id: "inbox" }),
		epicSummary({ id: "E-2", project_id: "other" }),
	];
	const scopes = [scope(1, "inbox"), scope(2, "other")];

	it("keeps a draft that still matches the data", () => {
		const fitted = fitDraftToProjects(
			values({ project_id: "inbox", epic_id: "E-1", scope_id: 1 }),
			projects,
			epics,
			scopes,
			"other",
		);

		expect(fitted.project_id).toBe("inbox");
		expect(fitted.epic_id).toBe("E-1");
		expect(fitted.scope_id).toBe(1);
	});

	it("falls back when the project is gone", () => {
		const fitted = fitDraftToProjects(
			values({ project_id: "deleted", epic_id: "E-1", scope_id: 1 }),
			projects,
			epics,
			scopes,
			"inbox",
		);

		expect(fitted.project_id).toBe("inbox");
		expect(fitted.epic_id).toBeNull();
		expect(fitted.scope_id).toBeNull();
	});

	it("drops an epic or scope of another project", () => {
		const fitted = fitDraftToProjects(
			values({ project_id: "inbox", epic_id: "E-2", scope_id: 2 }),
			projects,
			epics,
			scopes,
			"inbox",
		);

		expect(fitted.epic_id).toBeNull();
		expect(fitted.scope_id).toBeNull();
	});

	it("drops the epic of an epic draft", () => {
		const fitted = fitDraftToProjects(
			values({ project_id: "inbox", is_epic: true, epic_id: "E-1" }),
			projects,
			epics,
			scopes,
			"inbox",
		);

		expect(fitted.epic_id).toBeNull();
	});
});
