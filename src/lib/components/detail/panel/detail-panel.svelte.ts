import { untrack } from "svelte";
import type { DataAccess } from "#lib/data/data.svelte.ts";
import { taskHrefFor } from "#lib/navigation/href.ts";
import {
	type AttachmentTaskBumps,
	createSavedAttachments,
} from "#lib/state/attachments/attachments.svelte.ts";
import { createTaskDraft } from "#lib/state/drafts/task-draft.ts";
import type { TagEntry, TagPicker } from "#lib/state/tags/tags.svelte.ts";
import { buildTaskEditor } from "#lib/state/tasks/build-task-editor.ts";
import { createTaskFinder } from "#lib/state/tasks/task-finder.svelte.ts";
import type { TaskPanel } from "#lib/state/tasks/task-panel.ts";
import type { ProjectData } from "#lib/state/workspace/project-data.svelte.ts";
import type { TaskPatch } from "#lib/tasks/fields/fields.ts";
import { siblingEpics, validateTaskDraft } from "#lib/tasks/fields/fields.ts";
import { messageOf } from "#lib/tasks/presentation/display.ts";
import type { EpicProgress } from "#lib/tasks/progress/epic-progress.ts";
import { blockingIds } from "#lib/tasks/relations/blocking.ts";
import {
	addConnection,
	connectionCandidates,
	type LinkCommands,
	removeConnection,
} from "#lib/tasks/relations/connections.ts";
import type { LinkField } from "#lib/tasks/relations/links.ts";
import type {
	ClosedReason,
	EpicSummary,
	Project,
	Scope,
	Status,
	Task,
} from "#lib/types.ts";

export interface PanelTasks extends LinkCommands {
	save(id: string, patch: TaskPatch): Promise<Task>;
	close(id: string, reason: ClosedReason): Promise<Task>;
	moveTo(id: string, projectId: string): Promise<Task>;
	destroy(id: string): Promise<void>;
	pin(targets: string[]): Promise<void>;
	byId(id: string): Task | undefined;
	isAbsent(id: string): boolean;
	isFailed(id: string): boolean;
}

export interface PanelProjects {
	readonly all: Project[];
}

export interface PanelScopes {
	listFor(projectId: string): Scope[];
	create(input: { project_id: string; name: string }): Promise<{ id: number }>;
}

export interface PanelTags {
	picker(scope: TagEntry[]): TagPicker;
	create(name: string): Promise<unknown>;
}

export interface PanelProjectData {
	of(projectId: string): ProjectData | undefined;
	ensure(projectId: string): void;
}

export interface PanelComments {
	watch(taskId: string): void;
	load(taskId: string): Promise<void>;
	count(taskId: string): number;
}

export interface PanelStats {
	readonly epics: EpicSummary[];
}

export interface PanelEpicProgress {
	load(id: string): void;
	of(id: string): EpicProgress | null;
}

export interface PanelUi {
	readonly advanced: boolean;
	set(value: boolean): void;
}

export interface DetailPanelDeps {
	task: () => Task;
	data: DataAccess;
	tasks: PanelTasks;
	projects: PanelProjects;
	scopes: PanelScopes;
	tags: PanelTags;
	projectData: PanelProjectData;
	comments: PanelComments;
	stats: PanelStats;
	epicProgress: PanelEpicProgress;
	ui: PanelUi;
	bumpAttachments: AttachmentTaskBumps["bumpAttachments"];
	onclear: () => void;
	ondelete?: (id: string) => void;
	oncreatechild?: (task: Task) => void;
	onmoved?: (id: string) => void;
}

export function createDetailPanel(deps: DetailPanelDeps) {
	const task = $derived(deps.task());
	const taskId = $derived(task.id);
	const projectData = $derived(deps.projectData.of(task.project_id));
	const projectRepo = $derived(
		deps.projects.all.find((project) => project.id === task.project_id)?.repo ??
			null,
	);
	const tagPicker = $derived(deps.tags.picker(projectData?.tags ?? []));
	const epicProgress = $derived(
		task.is_epic ? deps.epicProgress.of(task.id) : null,
	);

	let saving = $state(false);
	let failure = $state<string | null>(null);
	let historyOpen = $state(false);
	let commentsOpen = $state(false);
	let dragging = $state(false);

	const attachments = createSavedAttachments(
		deps.data,
		() => task,
		() => ({ bumpAttachments: deps.bumpAttachments }),
	);
	const finder = createTaskFinder(deps.data);
	const searchTasks = finder.search;

	const canMarkBlocked = $derived(
		(task.blocked_by ?? []).length > 0 &&
			task.status !== "blocked" &&
			task.status !== "done",
	);
	const candidates = $derived(
		connectionCandidates(projectData?.tasks ?? [], finder.found, task),
	);

	$effect(() => {
		deps.projectData.ensure(task.project_id);
	});

	$effect(() => {
		if (task.is_epic) deps.epicProgress.load(task.id);
	});

	$effect(() => {
		const referenced = [
			...(task.relates_to ?? []),
			...(task.duplicates ?? []),
			...(task.duplicated_by ?? []),
			...(task.blocked_by ?? []),
			...blockingIds(task),
		];
		const missing = referenced.filter(
			(id) => deps.tasks.byId(id) === undefined && !deps.tasks.isAbsent(id),
		);
		if (missing.length === 0) return;
		void deps.tasks.pin(missing);
	});

	function unavailable(id: string): string | null {
		if (deps.tasks.byId(id) !== undefined) return null;
		if (deps.tasks.isAbsent(id))
			return `${id} is unavailable: the task is gone`;
		if (deps.tasks.isFailed(id)) return `${id} could not be loaded`;
		return `Loading ${id}…`;
	}

	$effect(() => {
		deps.comments.watch(taskId);
		void deps.comments.load(taskId).catch(() => {});
	});

	async function perform(work: () => Promise<Task>) {
		saving = true;
		failure = null;

		try {
			await work();
		} catch (error) {
			failure = messageOf(error);
		} finally {
			saving = false;
		}
	}

	function save(patch: TaskPatch) {
		void perform(() => deps.tasks.save(task.id, patch));
	}

	const drafts = createTaskDraft({
		save: (id, patch) => void perform(() => deps.tasks.save(id, patch)),
	});

	function draft(patch: TaskPatch) {
		drafts.draft(task.id, patch);
	}

	function cancelDraft() {
		drafts.cancel();
	}

	$effect(() => {
		const id = taskId;
		untrack(() => {
			drafts.release(id);
			historyOpen = false;
			commentsOpen = false;
		});
	});

	$effect(() => {
		const flush = drafts.flush;
		window.addEventListener("pagehide", flush);
		return () => window.removeEventListener("pagehide", flush);
	});

	$effect(() => () => drafts.flush());

	async function onnewscope(name: string): Promise<number> {
		const scope = await deps.scopes.create({
			project_id: task.project_id,
			name,
		});
		return scope.id;
	}

	function moveTo(projectId: string) {
		if (projectId === task.project_id) return;
		void perform(async () => {
			const moved = await deps.tasks.moveTo(task.id, projectId);
			deps.onmoved?.(moved.id);
			return moved;
		});
	}

	function createChild() {
		deps.oncreatechild?.(task);
	}

	function close(reason: ClosedReason) {
		void perform(() => deps.tasks.close(task.id, reason));
	}

	function setStatus(status: Status) {
		save({ status });
	}

	function addLinkField(field: LinkField, id: string) {
		void perform(() => addConnection(deps.tasks, task, field, id));
	}

	function removeLinkField(field: LinkField, id: string) {
		void perform(() => removeConnection(deps.tasks, task, field, id));
	}

	function reopen() {
		save({ status: "open" });
	}

	function saveTitle(title: string) {
		const invalid = validateTaskDraft({ title });
		if (invalid !== null) {
			failure = invalid;
			return;
		}
		if (title.trim() === task.title) return;
		draft({ title: title.trim() });
	}

	async function remove() {
		const id = task.id;
		saving = true;
		failure = null;

		try {
			await deps.tasks.destroy(id);
			deps.onclear();
			deps.ondelete?.(id);
		} catch (error) {
			failure = messageOf(error);
		} finally {
			saving = false;
		}
	}

	function takeFiles(files: File[]) {
		void attachments.addFiles(files);
	}

	function onkeydown(event: KeyboardEvent) {
		if (event.key !== "Escape") return;
		if (historyOpen) {
			historyOpen = false;
			return;
		}
		if (commentsOpen) {
			commentsOpen = false;
			return;
		}
		if (document.querySelector("dialog[open]") !== null) return;

		// NOTE: fields commit on change (blur), so the focused control must be
		// blurred before closing or its edit is lost.
		const active = document.activeElement;
		if (active instanceof HTMLElement) {
			active.blur();
		}

		// NOTE: a focused select swallows Escape (it belongs to the native
		// dropdown), so the first press only releases it; the second closes.
		if (active instanceof HTMLSelectElement) return;

		deps.onclear();
	}

	const editor = $derived(
		buildTaskEditor({
			kind: "edit",
			value: task,
			task,
			repo: projectRepo,
			epics: siblingEpics(deps.stats.epics, task),
			projects: deps.projects.all,
			scopes: deps.scopes.listFor(task.project_id),
			tagPicker,
			commentsCount: deps.comments.count(task.id),
			advancedOpen: deps.ui.advanced,
			candidates,
			canMarkBlocked,
			busy: saving,
			onfield: save,
			onproject: moveTo,
			onnewscope,
			onerror: (message) => (failure = message),
			onstatus: setStatus,
			onblockedreason: (reason) => save({ blocked_reason: reason }),
			ondraft: draft,
			oncanceldraft: cancelDraft,
			oncreatechild: createChild,
			oncomments: () => (commentsOpen = true),
			onunknowntag: async (name) => deps.tags.create(name),
			onlinkadd: addLinkField,
			onlinkremove: removeLinkField,
			linkHref: (id) => taskHrefFor(deps.tasks.byId, id),
			onlinksearch: searchTasks,
			linkUnavailable: unavailable,
			onmarkblocked: () => setStatus("blocked"),
			onadvancedchange: (value) => deps.ui.set(value),
		}),
	);

	const facade = {
		get task() {
			return task;
		},
		get epicProgress() {
			return epicProgress;
		},
		get saving() {
			return saving;
		},
		get failure() {
			return failure;
		},
		get repo() {
			return projectRepo;
		},
		get historyOpen() {
			return historyOpen;
		},
		get commentsOpen() {
			return commentsOpen;
		},
		openHistory() {
			historyOpen = true;
		},
		closeHistory() {
			historyOpen = false;
		},
		openComments() {
			commentsOpen = true;
		},
		closeComments() {
			commentsOpen = false;
		},
		reloadComments() {
			void deps.comments.load(task.id).catch(() => {});
		},
		close: deps.onclear,
		closeTask: close,
		reopen,
		remove,
		get editor() {
			return editor;
		},
		get attachments() {
			return attachments;
		},
		get dragging() {
			return dragging;
		},
		set dragging(value: boolean) {
			dragging = value;
		},
		onkeydown,
		takeFiles,
		saveTitle,
		cancelDraft,
	};

	return facade satisfies TaskPanel;
}

export type DetailPanel = ReturnType<typeof createDetailPanel>;
