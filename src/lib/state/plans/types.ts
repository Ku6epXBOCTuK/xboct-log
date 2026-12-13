import type { Document } from "#lib/api/plans/documents.ts";
import type {
	Plan,
	PlanNote,
	PlanWithCounts,
	TextRevision,
} from "#lib/api/plans/plans.ts";
import type {
	DataCell,
	DataLayer,
	EntityCollection,
} from "#lib/data/data.svelte.ts";
import type { WriteFailure } from "#lib/state/versioned-write.ts";
import type { Task } from "#lib/types.ts";

export type PlanStatusFilter = "all" | "active" | "closed";

export type PlanStatusGroup = Exclude<PlanStatusFilter, "all">;

export interface HiddenPlanNotice {
	planId: string;
	planName: string;
	group: PlanStatusGroup;
}

export type PlanField = "key" | "name" | "description";

export interface PlanFieldEdit {
	planId: string;
	field: PlanField;
	draft: string;
	version: string;
}

export interface NoteEdit {
	noteId: string;
	version: string;
	draft: string;
}

export interface PlanData {
	data: DataLayer;
	plans: EntityCollection<PlanWithCounts>;
	deleted: EntityCollection<Plan>;
	listIds: DataCell<string[]>;
	deletedIds: DataCell<string[]>;
	items: DataCell<Task[]>;
	candidates: DataCell<Task[]>;
	planDocuments: DataCell<Document[]>;
	allDocuments: DataCell<Document[]>;
	notes: DataCell<PlanNote[]>;
	deletedNotes: DataCell<PlanNote[]>;
	revisions: DataCell<TextRevision[]>;
}

export interface PlansState {
	showDeleted: boolean;
	deletedLoaded: boolean;
	revisionNoteId: string | null;
	noteDrafts: Record<string, string>;
	noteEdit: NoteEdit | null;
	fieldEdit: PlanFieldEdit | null;
	fieldSaving: boolean;
	fieldWrite: WriteFailure | null;
	noteWrite: WriteFailure | null;
	selectedDocument: string;
	dragKey: string | null;
	loaded: boolean;
	failed: boolean;
	creating: boolean;
	createFailed: boolean;
	openFailed: boolean;
	hiddenPlan: HiddenPlanNotice | null;
	statusSaving: boolean;
	statusWrite: WriteFailure | null;
	itemFailed: boolean;
	reorderFailed: boolean;
	documentFailed: boolean;
	revisionsFailed: boolean;
	deletedFailed: boolean;
	deleting: boolean;
	deleteFailed: boolean;
	restoringId: string | null;
	restoreFailed: boolean;
}
