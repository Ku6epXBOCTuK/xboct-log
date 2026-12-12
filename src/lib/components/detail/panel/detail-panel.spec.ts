import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { DataAccess } from "#lib/data/data.svelte.ts";
import type { TaskPatch } from "#lib/tasks/fields/fields.ts";
import type { ClosedReason, Task } from "#lib/types.ts";
import {
	createDetailPanel,
	type DetailPanelDeps,
} from "./detail-panel.svelte.ts";

class FakeElement {
	blur() {}
}
class FakeSelect extends FakeElement {}

function task(id: string): Task {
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
		status: "backlog",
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

function dataAccess(): DataAccess {
	return {
		cell<T>(_key: string, initial: T) {
			let value = initial;
			return {
				get value() {
					return value;
				},
				set(next: T) {
					value = next;
				},
			};
		},
		async load() {},
		touch() {},
	};
}

function setup() {
	const current = task("LOG-1");
	const tasks = {
		save: vi.fn(async (_id: string, _patch: TaskPatch) => current),
		close: vi.fn(async (_id: string, _reason: ClosedReason) => current),
		moveTo: vi.fn(async (_id: string, _project: string) => current),
		destroy: vi.fn(async (_id: string) => {}),
		pin: vi.fn(async (_ids: string[]) => {}),
		byId: vi.fn((id: string) => (id === current.id ? current : undefined)),
		isAbsent: vi.fn(() => false),
		isFailed: vi.fn(() => false),
		addBlocker: vi.fn(async () => current),
		removeBlocker: vi.fn(async () => current),
		addLink: vi.fn(async () => current),
		removeLink: vi.fn(async () => current),
	};
	const deps: DetailPanelDeps = {
		task: () => current,
		data: dataAccess(),
		tasks,
		projects: { all: [] },
		scopes: { listFor: () => [], create: vi.fn(async () => ({ id: 1 })) },
		tags: {
			picker: () => ({ suggestions: [], counts: {} }),
			create: vi.fn(async () => {}),
		},
		projectData: { of: () => undefined, ensure: vi.fn() },
		comments: { watch: vi.fn(), load: vi.fn(async () => {}), count: () => 0 },
		stats: { epics: [] },
		epicProgress: { load: vi.fn(), of: () => null },
		ui: { advanced: false, set: vi.fn() },
		bumpAttachments: vi.fn(),
		onclear: vi.fn(),
	};
	const panel = createDetailPanel(deps);
	return { panel, deps, tasks };
}

function escape(): KeyboardEvent {
	return { key: "Escape" } as KeyboardEvent;
}

beforeEach(() => {
	vi.stubGlobal("HTMLElement", FakeElement);
	vi.stubGlobal("HTMLSelectElement", FakeSelect);
	vi.stubGlobal("document", { querySelector: () => null, activeElement: null });
	vi.stubGlobal("window", {
		addEventListener: vi.fn(),
		removeEventListener: vi.fn(),
	});
});

afterEach(() => {
	vi.unstubAllGlobals();
});

describe("detail panel", () => {
	it("closes overlays before the panel on Escape", () => {
		const { panel, deps } = setup();
		panel.openHistory();
		panel.openComments();

		panel.onkeydown(escape());
		expect(panel.historyOpen).toBe(false);
		expect(panel.commentsOpen).toBe(true);
		expect(deps.onclear).not.toHaveBeenCalled();

		panel.onkeydown(escape());
		expect(panel.commentsOpen).toBe(false);
		expect(deps.onclear).not.toHaveBeenCalled();

		panel.onkeydown(escape());
		expect(deps.onclear).toHaveBeenCalledOnce();
	});

	it("keeps the panel open when a dialog or a select owns Escape", () => {
		const { panel, deps } = setup();
		vi.stubGlobal("document", {
			querySelector: () => ({}),
			activeElement: null,
		});
		panel.onkeydown(escape());
		expect(deps.onclear).not.toHaveBeenCalled();

		vi.stubGlobal("document", {
			querySelector: () => null,
			activeElement: new FakeSelect(),
		});
		panel.onkeydown(escape());
		expect(deps.onclear).not.toHaveBeenCalled();
	});

	it("reloads comments through the panel facade", () => {
		const { panel, deps } = setup();

		panel.reloadComments();

		expect(deps.comments.load).toHaveBeenCalledWith("LOG-1");
	});

	it("rejects an empty title without saving", () => {
		const { panel, tasks } = setup();

		panel.saveTitle("");

		expect(panel.failure).toBe("title cannot be empty");
		expect(tasks.save).not.toHaveBeenCalled();
	});
});
