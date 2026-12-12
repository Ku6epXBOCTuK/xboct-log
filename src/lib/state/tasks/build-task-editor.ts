import type { TagPicker } from "#lib/state/tags/tags.svelte.ts";
import type { TaskFieldValues, TaskPatch } from "#lib/tasks/fields/fields.ts";
import { blockingIds } from "#lib/tasks/relations/blocking.ts";
import type { ConnectionCandidates } from "#lib/tasks/relations/connections.ts";
import type { LinkField, TaskLinkDraft } from "#lib/tasks/relations/links.ts";
import type { EpicSummary, Project, Scope, Status, Task } from "#lib/types.ts";
import type { TaskEditor } from "./task-editor.ts";

export interface TaskEditorBase {
	value: TaskFieldValues;
	repo: string | null;
	epics: EpicSummary[];
	projects: Project[];
	scopes: Scope[];
	tagPicker: TagPicker;
	advancedOpen: boolean;
	onfield: (patch: TaskPatch) => void;
	onproject: (projectId: string) => void;
	onnewscope: (name: string) => Promise<number>;
	onerror: (message: string) => void;
	onunknowntag?: (tag: string) => Promise<unknown>;
	onadvancedchange: (open: boolean) => void;
}

export interface CreateEditorMode extends TaskEditorBase {
	kind: "create";
	links: TaskLinkDraft;
	candidates: Task[];
	status?: Status;
	linkHref: (id: string) => string | null;
	onlinkadd: (field: LinkField, id: string) => void;
	onlinkremove: (field: LinkField, id: string) => void;
	onlinkopen: (id: string) => void;
	onlinksearch: (query: string) => void;
}

export interface EditEditorMode extends TaskEditorBase {
	kind: "edit";
	task: Task;
	candidates: ConnectionCandidates;
	commentsCount: number;
	canMarkBlocked: boolean;
	busy: boolean;
	onstatus: (status: Status) => void;
	onblockedreason: (reason: string | null) => void;
	ondraft: (patch: TaskPatch) => void;
	oncanceldraft: () => void;
	oncreatechild: () => void;
	oncomments: () => void;
	onlinkadd: (field: LinkField, id: string) => void;
	onlinkremove: (field: LinkField, id: string) => void;
	linkHref: (id: string) => string | null;
	onlinksearch: (query: string) => void;
	linkUnavailable: (id: string) => string | null;
	onmarkblocked: () => void;
}

export function buildTaskEditor(
	mode: CreateEditorMode | EditEditorMode,
): TaskEditor {
	const base = {
		repo: mode.repo,
		epics: mode.epics,
		projects: mode.projects,
		scopes: mode.scopes,
		tagPicker: mode.tagPicker,
		advancedOpen: mode.advancedOpen,
		onfield: mode.onfield,
		onproject: mode.onproject,
		onnewscope: mode.onnewscope,
		onerror: mode.onerror,
		onunknowntag: mode.onunknowntag,
		onadvancedchange: mode.onadvancedchange,
	};

	if (mode.kind === "create") {
		return {
			...base,
			value: mode.value,
			editing: false,
			status: mode.status,
			statusWarn: mode.status !== undefined && mode.status !== "backlog",
			blockedReason: "",
			linkFields: mode.links,
			linkCandidates: mode.candidates,
			blockerCandidates: mode.candidates,
			canMarkBlocked: false,
			busy: false,
			onstatus: (status) => mode.onfield({ status }),
			onlinkadd: mode.onlinkadd,
			onlinkremove: mode.onlinkremove,
			linkHref: mode.linkHref,
			onlinkopen: mode.onlinkopen,
			onlinksearch: mode.onlinksearch,
		};
	}

	return {
		...base,
		value: mode.task,
		editing: true,
		taskId: mode.task.id,
		status: mode.task.status,
		statusWarn: false,
		blockedReason: mode.task.blocked_reason ?? "",
		commentsCount: mode.commentsCount,
		linkFields: {
			blocked_by: mode.task.blocked_by ?? [],
			blocks: blockingIds(mode.task),
			relates_to: mode.task.relates_to ?? [],
			duplicates: mode.task.duplicates ?? [],
			duplicated_by: mode.task.duplicated_by ?? [],
		},
		linkCandidates: mode.candidates.links,
		blockerCandidates: mode.candidates.blockers,
		canMarkBlocked: mode.canMarkBlocked,
		busy: mode.busy,
		onstatus: mode.onstatus,
		onblockedreason: mode.onblockedreason,
		ondraft: mode.ondraft,
		oncanceldraft: mode.oncanceldraft,
		oncreatechild: mode.oncreatechild,
		oncomments: mode.oncomments,
		onlinkadd: mode.onlinkadd,
		onlinkremove: mode.onlinkremove,
		linkHref: mode.linkHref,
		onlinksearch: mode.onlinksearch,
		linkUnavailable: mode.linkUnavailable,
		onmarkblocked: mode.onmarkblocked,
	};
}
