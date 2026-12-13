import {
	type Document,
	linkDocumentToPlan,
	unlinkDocumentFromPlan,
} from "#lib/api/plans/documents.ts";
import {
	addPlanItems,
	addPlanNote,
	deletePlanNote,
	editPlanNote,
	listPlanItems,
	listPlanNoteRevisions,
	listPlanNotes,
	type PlanNote,
	removePlanItem,
	reorderPlanItems,
	restorePlanNote,
} from "#lib/api/plans/plans.ts";
import { dataKey } from "#lib/data/data.svelte.ts";
import type { PlanView, ViewState } from "#lib/state/ui/view.svelte.ts";
import { versionedWrite } from "#lib/state/versioned-write.ts";
import type { PlanData, PlansState } from "./types.ts";

export function createPlanContent(
	state: PlansState,
	store: PlanData,
	view: ViewState<PlanView>,
	deps: {
		loadDetail: (id: string, force?: boolean) => Promise<void>;
		onMutate?: () => void;
	},
) {
	function detailId(): string | null {
		const id = view.current.selectedId ?? store.listIds.value[0] ?? null;
		return id === null ? null : store.plans.get(id) === undefined ? null : id;
	}

	async function changeItems(action: () => Promise<unknown>): Promise<void> {
		const id = detailId();
		if (id === null) return;
		state.itemFailed = false;
		try {
			await action();
			deps.onMutate?.();
		} catch {
			state.itemFailed = true;
		}
		await deps.loadDetail(id, true);
	}

	async function changeDocuments(
		action: () => Promise<Document>,
		apply: (document: Document) => void,
	): Promise<void> {
		if (detailId() === null) return;
		state.documentFailed = false;
		try {
			const document = await action();
			apply(document);
			deps.onMutate?.();
		} catch {
			state.documentFailed = true;
		}
	}

	async function changeNotes(
		action: () => Promise<PlanNote>,
		apply: (note: PlanNote) => void,
	): Promise<boolean> {
		if (detailId() === null) return false;
		state.noteWrite = null;
		state.revisionNoteId = null;
		store.revisions.set([]);
		try {
			apply(await action());
			deps.onMutate?.();
			return true;
		} catch {
			state.noteWrite = "failed";
			return false;
		}
	}

	async function showRevisions(noteId: string): Promise<void> {
		if (state.revisionNoteId === noteId) {
			state.revisionNoteId = null;
			store.revisions.set([]);
			return;
		}
		state.revisionNoteId = noteId;
		state.revisionsFailed = false;
		try {
			await store.data.load(
				dataKey("detail", "revisions", noteId),
				() => listPlanNoteRevisions({ note_id: noteId }),
				(revisions) => store.revisions.set(revisions),
			);
		} catch {
			store.revisions.set([]);
			state.revisionsFailed = true;
		}
	}

	async function moveItem(target: string): Promise<void> {
		const source = state.dragKey;
		state.dragKey = null;
		const id = detailId();
		if (source === null || source === target || id === null) return;

		const items = store.items.value;
		const from = items.findIndex((item) => item.id === source);
		const to = items.findIndex((item) => item.id === target);
		if (from < 0 || to < 0) return;

		const next = [...items];
		const [moved] = next.splice(from, 1);
		next.splice(to, 0, moved);
		store.items.set(next);
		state.reorderFailed = false;

		try {
			const members = await listPlanItems({
				plan_id: id,
				limit: 1000,
				include_epics: true,
				unfinished: false,
			});
			const visible = new Set(items.map((item) => item.id));
			const reordered = next.map((item) => item.id);
			let cursor = 0;
			const task_ids = members.items.map((item) =>
				visible.has(item.id) ? reordered[cursor++] : item.id,
			);
			await reorderPlanItems({ plan_id: id, task_ids });
			deps.onMutate?.();
		} catch {
			state.reorderFailed = true;
			await deps.loadDetail(id, true);
		}
	}

	return {
		showRevisions,
		moveItem,
		addItems(planId: string, ids: string[]) {
			return changeItems(() =>
				addPlanItems({ plan_id: planId, task_ids: ids }),
			);
		},
		removeItem(planId: string, id: string) {
			return changeItems(() =>
				removePlanItem({ plan_id: planId, task_id: id }),
			);
		},
		linkDocument(planId: string, id: string) {
			return changeDocuments(
				() => linkDocumentToPlan({ plan_id: planId, document_id: id }),
				(document) => {
					store.planDocuments.set([...store.planDocuments.value, document]);
				},
			);
		},
		unlinkDocument(planId: string, id: string) {
			return changeDocuments(
				() => unlinkDocumentFromPlan({ plan_id: planId, document_id: id }),
				(document) => {
					store.planDocuments.set(
						store.planDocuments.value.filter((item) => item.id !== document.id),
					);
				},
			);
		},
		async addNote(planId: string, taskId: string, body: string) {
			const trimmed = body.trim();
			if (trimmed === "") return false;
			const saved = await changeNotes(
				() => addPlanNote({ plan_id: planId, task_id: taskId, body: trimmed }),
				(note) => {
					store.notes.set([...store.notes.value, note]);
				},
			);
			if (saved) state.noteDrafts[taskId] = "";
			return saved;
		},
		async editNote() {
			const edit = state.noteEdit;
			if (edit === null) return;
			const trimmed = edit.draft.trim();
			if (trimmed === "") return;
			const id = detailId();
			if (id === null) return;

			state.noteWrite = null;
			const result = await versionedWrite(
				() =>
					editPlanNote({
						note_id: edit.noteId,
						body: trimmed,
						expected_edited_at: edit.version,
					}),
				async () => {
					const notes = await listPlanNotes({ plan_id: id });
					store.notes.set(notes);
					const fresh = notes.find((item) => item.id === edit.noteId);
					if (fresh === undefined) throw new Error("note is gone");
					return fresh;
				},
			);

			if (result.kind === "ok") {
				store.notes.set(
					store.notes.value.map((item) =>
						item.id === result.value.id ? result.value : item,
					),
				);
				if (state.noteEdit?.noteId === edit.noteId) {
					state.noteEdit = null;
					state.noteWrite = null;
				}
				deps.onMutate?.();
				return;
			}
			if (state.noteEdit?.noteId !== edit.noteId) return;
			if (result.kind === "stale") {
				state.noteEdit = {
					...edit,
					version: result.value.edited_at ?? result.value.created_at,
				};
				state.noteWrite = "stale";
			} else {
				state.noteWrite = "failed";
			}
		},
		removeNote(noteId: string) {
			return changeNotes(
				() => deletePlanNote({ note_id: noteId }),
				(note) => {
					store.notes.set(
						store.notes.value.filter((item) => item.id !== note.id),
					);
					store.deletedNotes.set([...store.deletedNotes.value, note]);
				},
			);
		},
		restoreNote(noteId: string) {
			return changeNotes(
				() => restorePlanNote({ note_id: noteId }),
				(note) => {
					store.deletedNotes.set(
						store.deletedNotes.value.filter((item) => item.id !== note.id),
					);
					store.notes.set([...store.notes.value, note]);
				},
			);
		},
	};
}
