import { describe, expect, it, vi } from "vitest";
import {
	createDraftStore,
	type SavedDraft,
} from "#lib/state/drafts/draft.svelte.ts";
import { blankTaskDraft } from "#lib/tasks/fields/fields.ts";
import { emptyLinkDraft } from "#lib/tasks/relations/links.ts";
import type { Project, Task } from "#lib/types.ts";
import { createFormDraft, type FormDraftDeps } from "./form-draft.svelte.ts";
import { createFormLinks } from "./form-links.svelte.ts";

function project(id: string): Project {
	return {
		id,
		slug: id.toLowerCase(),
		name: id,
		prefix: id,
		repo: null,
		created_at: "2026-01-01T00:00:00.000Z",
		archived_at: null,
	};
}

function task(id: string, status: Task["status"] = "open"): Task {
	return {
		attachments_count: 0,
		blocked_by: [],
		blocks: [],
		relates_to: [],
		duplicates: [],
		duplicated_by: [],
		plan_ids: [],
		id,
		project_id: "SPA",
		number: 1,
		title: id,
		description: "",
		status,
		priority: "medium",
		is_epic: false,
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
	};
}

function draftSetup(committed = false) {
	const draftStore = createDraftStore();
	const links = { current: emptyLinkDraft() };
	const deps: FormDraftDeps = {
		projects: () => [project("SPA")],
		epics: () => [],
		scopes: () => [],
		initialProject: "SPA",
		draftStore,
		committed: () => committed,
		links: () => links.current,
		files: () => [],
	};
	const save = vi.spyOn(draftStore, "save");
	const draft = createFormDraft(deps);
	return { draft, save, links };
}

describe("new task draft", () => {
	it("does not autosave an empty or already committed draft", () => {
		const empty = draftSetup();
		expect(empty.save).not.toHaveBeenCalled();

		const committed = draftSetup(true);
		committed.draft.title = "Discarded";
		expect(committed.save).not.toHaveBeenCalled();
	});

	it("restores a saved draft into the available projects", () => {
		const { draft } = draftSetup();
		const values = blankTaskDraft({ epicId: null, scopeId: null }, []);
		const saved: SavedDraft = {
			values: { ...values, project_id: "GONE", description: "restored" },
			title: "Old title",
		};

		draft.restore(saved);

		expect(draft.values.project_id).toBe("SPA");
		expect(draft.values.description).toBe("restored");
		expect(draft.title).toBe("Old title");
	});

	it("resets the title but keeps the selected project and scope", () => {
		const { draft } = draftSetup();
		draft.title = "Old title";
		draft.values.scope_id = 2;

		draft.reset();

		expect(draft.title).toBe("");
		expect(draft.values.project_id).toBe("SPA");
		expect(draft.values.scope_id).toBe(2);
	});
});

describe("new task links", () => {
	it("merges open candidates and tracks chosen links", () => {
		const tasks = [task("LOG-1"), task("LOG-2"), task("LOG-3", "done")];
		const links = createFormLinks({
			found: () => [task("LOG-2")],
			projectTasks: () => tasks,
			byId: (id) => tasks.find((item) => item.id === id),
		});

		expect(links.candidates.map((item) => item.id)).toEqual(["LOG-1", "LOG-2"]);

		links.add("relates_to", "LOG-2");
		expect(links.links.relates_to).toEqual(["LOG-2"]);

		links.remove("relates_to", "LOG-2");
		expect(links.links.relates_to).toEqual([]);
	});
});
