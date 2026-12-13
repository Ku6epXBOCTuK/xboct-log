import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Document } from "#lib/api/plans/documents.ts";
import type { Plan, PlanNote, PlanWithCounts } from "#lib/api/plans/plans.ts";
import { ApiError } from "#lib/api/system/client.ts";
import { createDataLayer } from "#lib/data/data.svelte.ts";
import type { Task } from "#lib/types.ts";

const getPlans = vi.fn();
const getPlan = vi.fn();
const createPlan = vi.fn();
const updatePlan = vi.fn();
const deletePlan = vi.fn();
const restorePlan = vi.fn();
const addPlanItems = vi.fn();
const listPlanItems = vi.fn();
const removePlanItem = vi.fn();
const reorderPlanItems = vi.fn();
const listPlanNotes = vi.fn();
const addPlanNote = vi.fn();
const editPlanNote = vi.fn();
const deletePlanNote = vi.fn();
const listDeletedPlanNotes = vi.fn();
const restorePlanNote = vi.fn();
const listPlanNoteRevisions = vi.fn();
const getTasks = vi.fn();
const getDocuments = vi.fn();
const getPlanDocuments = vi.fn();
const linkDocumentToPlan = vi.fn();
const unlinkDocumentFromPlan = vi.fn();

vi.mock("#lib/api/plans/plans.ts", () => ({
	getPlans: (input: unknown) => getPlans(input),
	getPlan: (input: unknown) => getPlan(input),
	createPlan: (input: unknown) => createPlan(input),
	updatePlan: (input: unknown) => updatePlan(input),
	deletePlan: (input: unknown) => deletePlan(input),
	restorePlan: (input: unknown) => restorePlan(input),
	addPlanItems: (input: unknown) => addPlanItems(input),
	listPlanItems: (input: unknown) => listPlanItems(input),
	removePlanItem: (input: unknown) => removePlanItem(input),
	reorderPlanItems: (input: unknown) => reorderPlanItems(input),
	listPlanNotes: (input: unknown) => listPlanNotes(input),
	addPlanNote: (input: unknown) => addPlanNote(input),
	editPlanNote: (input: unknown) => editPlanNote(input),
	deletePlanNote: (input: unknown) => deletePlanNote(input),
	listDeletedPlanNotes: (input: unknown) => listDeletedPlanNotes(input),
	restorePlanNote: (input: unknown) => restorePlanNote(input),
	listPlanNoteRevisions: (input: unknown) => listPlanNoteRevisions(input),
}));

vi.mock("#lib/api/tasks/tasks.ts", () => ({
	getTasks: (input: unknown) => getTasks(input),
}));

vi.mock("#lib/api/plans/documents.ts", () => ({
	getDocuments: (input: unknown) => getDocuments(input),
	getPlanDocuments: (input: unknown) => getPlanDocuments(input),
	linkDocumentToPlan: (input: unknown) => linkDocumentToPlan(input),
	unlinkDocumentFromPlan: (input: unknown) => unlinkDocumentFromPlan(input),
}));

const { createPlanStore } = await import("#lib/state/plans/plans.svelte.ts");
const { createViewState, DEFAULT_PLAN_VIEW } = await import(
	"#lib/state/ui/view.svelte.ts"
);

const DATE = "2026-01-01T00:00:00.000Z";

function plan(id: string, extra: Partial<Plan> = {}): Plan {
	return {
		id,
		key: id,
		number: Number(id.split("-")[1]),
		name: id,
		description: "",
		status: "backlog",
		created_at: DATE,
		updated_at: DATE,
		closed_at: null,
		deleted_at: null,
		...extra,
	};
}

function listed(
	entry: Plan,
	extra: Partial<PlanWithCounts> = {},
): PlanWithCounts {
	return {
		...entry,
		tasks_count: 0,
		closed_tasks_count: 0,
		...extra,
	};
}

function task(id: string, extra: Partial<Task> = {}): Task {
	return {
		attachments_count: 0,
		blocked_by: [],
		blocks: [],
		relates_to: [],
		duplicates: [],
		duplicated_by: [],
		plan_ids: [],
		id,
		project_id: "spa",
		number: Number(id.split("-")[1]),
		title: id,
		description: "",
		status: "open",
		priority: "medium",
		is_epic: false,
		epic_id: null,
		scope_id: null,
		estimate: null,
		assignee: null,
		due_at: null,
		tags: [],
		created_at: DATE,
		updated_at: DATE,
		closed_at: null,
		closed_reason: null,
		blocked_reason: null,
		deleted_at: null,
		...extra,
	};
}

function note(
	id: string,
	key: string,
	extra: Partial<PlanNote> = {},
): PlanNote {
	return {
		id,
		plan_id: "PL-1",
		key,
		body: "body",
		created_at: DATE,
		edited_at: null,
		deleted_at: null,
		...extra,
	};
}

function document(id: string, extra: Partial<Document> = {}): Document {
	return {
		id,
		project_id: "spa",
		number: Number(id.split("-")[1]),
		key: id,
		kind: "adr",
		title: id,
		body: "",
		status: "draft",
		created_at: DATE,
		updated_at: DATE,
		closed_at: null,
		deleted_at: null,
		...extra,
	};
}

beforeEach(() => {
	vi.resetAllMocks();
	getPlans.mockImplementation((input: { deleted_only?: boolean } = {}) =>
		Promise.resolve(
			input.deleted_only
				? []
				: [listed(plan("PL-1"), { tasks_count: 2, closed_tasks_count: 1 })],
		),
	);
	getPlan.mockResolvedValue(
		listed(plan("PL-1"), { tasks_count: 2, closed_tasks_count: 1 }),
	);
	getTasks.mockResolvedValue({ items: [task("SPA-1")], total: 1 });
	listPlanItems.mockResolvedValue({ items: [task("SPA-1")], total: 1 });
	getDocuments.mockResolvedValue([]);
	getPlanDocuments.mockResolvedValue([]);
	listPlanNotes.mockResolvedValue([]);
	listDeletedPlanNotes.mockResolvedValue([]);
	listPlanNoteRevisions.mockResolvedValue([]);
});

async function loaded(
	onMutate?: () => void,
	view = createViewState(DEFAULT_PLAN_VIEW),
) {
	const store = createPlanStore(createDataLayer(), view, onMutate);
	await store.reloadPlans(store.statusFilter, store.query);
	await store.loadDetail("PL-1");
	getPlans.mockClear();
	getPlan.mockClear();
	return store;
}

describe("plan store mutations", () => {
	it("applies the status response locally and reports the mutation once", async () => {
		const onMutate = vi.fn();
		const store = await loaded(onMutate);
		updatePlan.mockResolvedValue(
			plan("PL-1", {
				status: "done",
				updated_at: "2026-02-02T00:00:00.000Z",
			}),
		);

		await store.changeStatus("done", DATE);

		expect(updatePlan).toHaveBeenCalledWith({
			plan_id: "PL-1",
			patch: { status: "done" },
			expected_updated_at: DATE,
		});
		expect(store.detail?.status).toBe("done");
		expect(store.detail?.updated_at).toBe("2026-02-02T00:00:00.000Z");
		expect(store.plans).toHaveLength(0);
		expect(store.activeId).toBe("PL-1");
		expect(store.hiddenPlan).toEqual({
			planId: "PL-1",
			planName: "PL-1",
			group: "closed",
		});
		expect(onMutate).toHaveBeenCalledTimes(1);
		expect(getPlans).not.toHaveBeenCalled();
	});

	it("keeps the status and reports a failed write", async () => {
		const onMutate = vi.fn();
		const store = await loaded(onMutate);
		updatePlan.mockRejectedValue(new Error("offline"));

		await store.changeStatus("done", DATE);

		expect(store.detail?.status).toBe("backlog");
		expect(store.plans[0]?.status).toBe("backlog");
		expect(store.statusWrite).toBe("failed");
		expect(onMutate).not.toHaveBeenCalled();
	});

	it("applies edited fields without reloading the list or the detail", async () => {
		const onMutate = vi.fn();
		const store = await loaded(onMutate);
		updatePlan.mockResolvedValue(
			plan("PL-1", { name: "Renamed", key: "PL-99" }),
		);
		store.startEdit("name");
		store.setFieldDraft("Renamed");

		await store.saveEdit();

		expect(store.detail?.name).toBe("Renamed");
		expect(store.detail?.key).toBe("PL-99");
		expect(store.detail?.tasks_count).toBe(2);
		expect(store.plans[0]?.name).toBe("Renamed");
		expect(store.editedField).toBeNull();
		expect(updatePlan).toHaveBeenCalledWith({
			plan_id: "PL-1",
			patch: { name: "Renamed" },
			expected_updated_at: DATE,
		});
		expect(onMutate).toHaveBeenCalledTimes(1);
		expect(getPlans).not.toHaveBeenCalled();
		expect(getPlan).not.toHaveBeenCalled();
	});

	function staleError(): ApiError {
		return new ApiError(409, "conflict", "plan PL-1 changed", "stale_version");
	}

	it("a stale field save rereads the plan, keeps the draft and retries with the new version", async () => {
		const onMutate = vi.fn();
		const store = await loaded(onMutate);
		const remote = plan("PL-1", {
			name: "Remote",
			updated_at: "2026-03-03T00:00:00.000Z",
		});
		updatePlan
			.mockRejectedValueOnce(staleError())
			.mockResolvedValueOnce(plan("PL-1", { name: "Draft" }));
		getPlan.mockResolvedValueOnce(listed(remote));

		store.startEdit("name");
		store.setFieldDraft("Draft");
		await store.saveEdit();

		expect(getPlan).toHaveBeenCalledWith({ plan_id: "PL-1" });
		expect(store.detail?.name).toBe("Remote");
		expect(store.editedField).toBe("name");
		expect(store.fieldDraft).toBe("Draft");
		expect(store.fieldWrite).toBe("stale");
		expect(onMutate).not.toHaveBeenCalled();

		await store.saveEdit();

		expect(updatePlan).toHaveBeenLastCalledWith({
			plan_id: "PL-1",
			patch: { name: "Draft" },
			expected_updated_at: remote.updated_at,
		});
		expect(store.editedField).toBeNull();
		expect(store.fieldWrite).toBeNull();
		expect(onMutate).toHaveBeenCalledTimes(1);
	});

	it("a duplicate plan id stays a field failure, not a stale edit", async () => {
		const store = await loaded();
		updatePlan.mockRejectedValueOnce(
			new ApiError(409, "conflict", "plan key PL-99 already in use"),
		);

		store.startEdit("key");
		store.setFieldDraft("PL-99");
		await store.saveEdit();

		expect(getPlan).not.toHaveBeenCalled();
		expect(store.fieldWrite).toBe("failed");
		expect(store.fieldDraft).toBe("PL-99");
	});

	it("a failed reread after a stale write reports a field failure", async () => {
		const store = await loaded();
		updatePlan.mockRejectedValueOnce(staleError());
		getPlan.mockRejectedValueOnce(new Error("offline"));

		store.startEdit("name");
		store.setFieldDraft("Draft");
		await store.saveEdit();

		expect(store.fieldWrite).toBe("failed");
		expect(store.fieldDraft).toBe("Draft");
	});

	it("a stale status write rereads the plan and accepts a retry", async () => {
		const onMutate = vi.fn();
		const store = await loaded(onMutate);
		const remote = plan("PL-1", {
			status: "active",
			updated_at: "2026-03-03T00:00:00.000Z",
		});
		updatePlan
			.mockRejectedValueOnce(staleError())
			.mockResolvedValueOnce(plan("PL-1", { status: "done" }));
		getPlan.mockResolvedValueOnce(listed(remote));

		await store.changeStatus("done", DATE);

		expect(store.detail?.status).toBe("active");
		expect(store.statusWrite).toBe("stale");
		expect(onMutate).not.toHaveBeenCalled();

		await store.changeStatus("done", remote.updated_at);

		expect(updatePlan).toHaveBeenLastCalledWith({
			plan_id: "PL-1",
			patch: { status: "done" },
			expected_updated_at: remote.updated_at,
		});
		expect(store.detail?.status).toBe("done");
		expect(store.statusWrite).toBeNull();
		expect(onMutate).toHaveBeenCalledTimes(1);
	});

	it("returns a plan to the list when its status matches the filter again", async () => {
		const store = await loaded();
		updatePlan.mockResolvedValue(
			plan("PL-1", {
				status: "done",
				updated_at: "2026-02-02T00:00:00.000Z",
			}),
		);

		await store.changeStatus("done", DATE);

		expect(store.plans).toHaveLength(0);

		updatePlan.mockResolvedValue(
			plan("PL-1", {
				status: "active",
				updated_at: "2026-03-03T00:00:00.000Z",
			}),
		);

		await store.changeStatus("active", "2026-02-02T00:00:00.000Z");

		expect(store.plans.map((item) => item.id)).toEqual(["PL-1"]);
		expect(store.hiddenPlan).toBeNull();
	});

	it("restores a plan into the list only when its status matches the filter", async () => {
		const store = await loaded();
		restorePlan.mockResolvedValue(plan("PL-9", { status: "done" }));

		await store.restore("PL-9");

		expect(store.plans.map((item) => item.id)).toEqual(["PL-1"]);
		expect(store.hiddenPlan?.group).toBe("closed");
	});

	it("a detail read that resolves after a save cannot overwrite the saved name", async () => {
		const store = await loaded();
		let resolvePlan!: (value: PlanWithCounts) => void;
		getPlan.mockImplementationOnce(
			() => new Promise<PlanWithCounts>((done) => (resolvePlan = done)),
		);
		const pending = store.loadDetail("PL-1", true);

		updatePlan.mockResolvedValue(plan("PL-1", { name: "Renamed" }));
		store.startEdit("name");
		store.setFieldDraft("Renamed");
		await store.saveEdit();
		resolvePlan(listed(plan("PL-1")));
		await pending;

		expect(store.detail?.name).toBe("Renamed");
		expect(store.plans[0]?.name).toBe("Renamed");
	});

	it("keeps the filter and opens a created plan from another group", async () => {
		const onMutate = vi.fn();
		const store = await loaded(onMutate);
		createPlan.mockResolvedValue(
			plan("PL-2", { name: "Alpha", status: "done" }),
		);

		await store.create("Alpha", "done");

		expect(createPlan).toHaveBeenCalledWith({ name: "Alpha", status: "done" });
		expect(store.statusFilter).toBe("active");
		expect(store.detail?.tasks_count).toBe(0);
		expect(store.plans.map((item) => item.id)).toEqual(["PL-1"]);
		expect(store.activeId).toBe("PL-2");
		expect(store.hiddenPlan).toEqual({
			planId: "PL-2",
			planName: "Alpha",
			group: "closed",
		});
		expect(onMutate).toHaveBeenCalledTimes(1);
		expect(getPlans).not.toHaveBeenCalled();
	});

	it("adds a created plan to the list when its status matches the filter", async () => {
		const store = await loaded();
		createPlan.mockResolvedValue(plan("PL-2", { name: "Zulu" }));

		await store.create("Zulu", "backlog");

		expect(store.statusFilter).toBe("active");
		expect(store.plans.map((item) => item.id)).toEqual(["PL-1", "PL-2"]);
		expect(store.hiddenPlan).toBeNull();
	});

	it("keeps the All filter and shows a created plan in it", async () => {
		const store = await loaded();
		await store.setStatusFilter("all");
		createPlan.mockResolvedValue(
			plan("PL-2", { name: "Zulu", status: "done" }),
		);

		await store.create("Zulu", "done");

		expect(store.statusFilter).toBe("all");
		expect(store.plans.map((item) => item.id)).toContain("PL-2");
		expect(store.hiddenPlan).toBeNull();
	});

	it("opens a plan from another group without switching the filter", async () => {
		const onMutate = vi.fn();
		const store = await loaded(onMutate);
		getPlan.mockResolvedValue(
			listed(plan("PL-2", { name: "Beta", status: "cancelled" }), {
				tasks_count: 3,
			}),
		);

		await store.open("PL-2");

		expect(store.statusFilter).toBe("active");
		expect(store.detail?.tasks_count).toBe(3);
		expect(store.plans.map((item) => item.id)).toEqual(["PL-1"]);
		expect(store.activeId).toBe("PL-2");
		expect(store.hiddenPlan).toEqual({
			planId: "PL-2",
			planName: "Beta",
			group: "closed",
		});
		expect(onMutate).toHaveBeenCalledTimes(1);
		expect(getPlans).not.toHaveBeenCalled();
	});

	it("clears the notice when its group is selected or it is dismissed", async () => {
		const store = await loaded();
		createPlan.mockResolvedValue(
			plan("PL-2", { name: "Alpha", status: "done" }),
		);

		await store.create("Alpha", "done");
		await store.setStatusFilter("closed");

		expect(store.hiddenPlan).toBeNull();

		await store.setStatusFilter("active");
		await store.create("Alpha", "done");
		expect(store.hiddenPlan).not.toBeNull();
		store.dismissHiddenPlan();
		expect(store.hiddenPlan).toBeNull();
	});

	it("applies note and document responses and reports both mutations", async () => {
		const onMutate = vi.fn();
		const store = await loaded(onMutate);
		addPlanNote.mockResolvedValue(note("N-1", "SPA-1", { body: "check" }));
		linkDocumentToPlan.mockResolvedValue(document("D-1", { title: "Doc" }));

		await store.addNote("PL-1", "SPA-1", "check");
		await store.linkDocument("PL-1", "D-1");

		expect(store.notes.map((item) => item.body)).toEqual(["check"]);
		expect(store.noteDrafts["SPA-1"]).toBe("");
		expect(store.planDocuments.map((item) => item.id)).toEqual(["D-1"]);
		expect(onMutate).toHaveBeenCalledTimes(2);
		expect(getPlans).not.toHaveBeenCalled();
		expect(getPlan).not.toHaveBeenCalled();
	});

	it("a stale note edit rereads the note, keeps the draft and retries with the new version", async () => {
		const onMutate = vi.fn();
		const remoteVersion = "2026-03-03T00:00:00.000Z";
		listPlanNotes
			.mockResolvedValueOnce([note("N-1", "SPA-1", { body: "old" })])
			.mockResolvedValue([
				note("N-1", "SPA-1", { body: "remote", edited_at: remoteVersion }),
			]);
		const store = await loaded(onMutate);
		editPlanNote.mockRejectedValueOnce(staleError()).mockResolvedValueOnce(
			note("N-1", "SPA-1", {
				body: "mine",
				edited_at: "2026-03-04T00:00:00.000Z",
			}),
		);

		store.startEditNote(note("N-1", "SPA-1", { body: "old" }));
		store.setEditDraft("mine");
		await store.editNote();

		expect(editPlanNote).toHaveBeenCalledWith({
			note_id: "N-1",
			body: "mine",
			expected_edited_at: DATE,
		});
		expect(editPlanNote).toHaveBeenCalledTimes(1);
		expect(listPlanNotes).toHaveBeenCalledTimes(2);
		expect(store.noteWrite).toBe("stale");
		expect(store.notes[0]?.body).toBe("remote");
		expect(store.noteEdit).toEqual({
			noteId: "N-1",
			version: remoteVersion,
			draft: "mine",
		});
		expect(store.noteWrite).toBe("stale");
		expect(onMutate).not.toHaveBeenCalled();

		await store.editNote();

		expect(editPlanNote).toHaveBeenLastCalledWith({
			note_id: "N-1",
			body: "mine",
			expected_edited_at: remoteVersion,
		});
		expect(store.notes[0]?.body).toBe("mine");
		expect(store.noteEdit).toBeNull();
		expect(store.noteWrite).toBeNull();
		expect(onMutate).toHaveBeenCalledTimes(1);
	});

	it("a note conflict without the stale reason stays a failed write and keeps the draft", async () => {
		const store = await loaded();
		editPlanNote.mockRejectedValueOnce(
			new ApiError(409, "conflict", "the note is deleted"),
		);
		store.startEditNote(note("N-1", "SPA-1"));
		store.setEditDraft("mine");
		listPlanNotes.mockClear();

		await store.editNote();

		expect(listPlanNotes).not.toHaveBeenCalled();
		expect(store.noteEdit).toEqual({
			noteId: "N-1",
			version: DATE,
			draft: "mine",
		});
		expect(store.noteWrite).toBe("failed");
	});

	it("a failed note reread reports a failed write and keeps the draft", async () => {
		const store = await loaded();
		editPlanNote.mockRejectedValueOnce(staleError());
		listPlanNotes.mockRejectedValueOnce(new Error("offline"));
		store.startEditNote(note("N-1", "SPA-1"));
		store.setEditDraft("mine");

		await store.editNote();

		expect(store.noteEdit).not.toBeNull();
		expect(store.noteWrite).toBe("failed");
	});

	it("keeps the add-note draft when the write fails", async () => {
		const store = await loaded();
		addPlanNote.mockRejectedValueOnce(new Error("offline"));
		store.setNoteDraft("SPA-1", "check");

		const saved = await store.addNote("PL-1", "SPA-1", "check");

		expect(saved).toBe(false);
		expect(store.noteDrafts["SPA-1"]).toBe("check");
	});

	it("moves deleted and restored notes between lists locally", async () => {
		const onMutate = vi.fn();
		listPlanNotes.mockResolvedValue([note("N-1", "SPA-1", { body: "check" })]);
		const store = await loaded(onMutate);
		deletePlanNote.mockResolvedValue(
			note("N-1", "SPA-1", { body: "check", deleted_at: DATE }),
		);
		restorePlanNote.mockResolvedValue(note("N-1", "SPA-1", { body: "check" }));

		await store.removeNote("N-1");
		expect(store.notes).toHaveLength(0);
		expect(store.deletedNotes).toHaveLength(1);

		await store.restoreNote("N-1");
		expect(store.notes).toHaveLength(1);
		expect(store.deletedNotes).toHaveLength(0);
		expect(onMutate).toHaveBeenCalledTimes(2);
		expect(getPlan).not.toHaveBeenCalled();
	});

	it("reports an item mutation and refreshes only the detail", async () => {
		const onMutate = vi.fn();
		const store = await loaded(onMutate);
		addPlanItems.mockResolvedValue({ items: [{ key: "SPA-1" }] });

		await store.addItems("PL-1", ["SPA-1"]);

		expect(store.itemFailed).toBe(false);
		expect(onMutate).toHaveBeenCalledTimes(1);
		expect(getPlan).toHaveBeenCalledTimes(1);
		expect(getPlans).not.toHaveBeenCalled();
	});

	it("keeps the optimistic order on reorder and reloads the detail on failure", async () => {
		const onMutate = vi.fn();
		listPlanItems.mockResolvedValue({
			items: [task("SPA-1"), task("SPA-2")],
			total: 2,
		});
		const store = await loaded(onMutate);
		store.setDragKey("SPA-1");
		reorderPlanItems.mockResolvedValue([]);

		await store.moveItem("SPA-2");
		expect(store.items.map((item) => item.id)).toEqual(["SPA-2", "SPA-1"]);
		expect(onMutate).toHaveBeenCalledTimes(1);

		store.setDragKey("SPA-2");
		reorderPlanItems.mockRejectedValue(new Error("offline"));
		await store.moveItem("SPA-1");
		expect(store.reorderFailed).toBe(true);
		expect(store.items.map((item) => item.id)).toEqual(["SPA-1", "SPA-2"]);
		expect(onMutate).toHaveBeenCalledTimes(1);
	});

	it("still reloads the list for read-side filters", async () => {
		const onMutate = vi.fn();
		const store = await loaded(onMutate);

		await store.setQuery("alpha");

		expect(getPlans).toHaveBeenCalledTimes(1);
		expect(onMutate).not.toHaveBeenCalled();
	});

	it("reloads once when the status filter changes", async () => {
		const onMutate = vi.fn();
		const store = await loaded(onMutate);

		await store.setStatusFilter("closed");

		expect(getPlans).toHaveBeenCalledTimes(1);
		expect(onMutate).not.toHaveBeenCalled();
	});

	it("keeps the filter and the selection in the shared view across stores", async () => {
		const view = createViewState(DEFAULT_PLAN_VIEW);
		const first = await loaded(undefined, view);

		await first.setStatusFilter("closed");
		first.select("PL-1");

		expect(view.current.statusFilter).toBe("closed");
		expect(view.current.query).toBe("");
		expect(view.current.selectedId).toBe("PL-1");

		const second = await loaded(undefined, view);

		expect(second.statusFilter).toBe("closed");
		expect(second.activeId).toBe("PL-1");
	});

	it("keeps hidden epics in the reorder list", async () => {
		listPlanItems.mockImplementation((input: { include_epics?: boolean }) =>
			Promise.resolve(
				input.include_epics
					? {
							items: [
								task("SPA-1"),
								task("SPA-3", { is_epic: true }),
								task("SPA-2"),
							],
							total: 3,
						}
					: { items: [task("SPA-1"), task("SPA-2")], total: 2 },
			),
		);
		const store = await loaded();
		store.setDragKey("SPA-1");
		reorderPlanItems.mockResolvedValue([]);

		await store.moveItem("SPA-2");

		expect(reorderPlanItems).toHaveBeenCalledWith({
			plan_id: "PL-1",
			task_ids: ["SPA-2", "SPA-3", "SPA-1"],
		});
	});
});
