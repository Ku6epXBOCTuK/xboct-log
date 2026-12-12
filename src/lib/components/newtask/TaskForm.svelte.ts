import { untrack } from "svelte";
import { taskHrefFor } from "#lib/navigation/href.ts";
import { createDraftAttachments } from "#lib/state/attachments/attachments.svelte.ts";
import { useBoard } from "#lib/state/board.svelte.ts";
import { buildTaskEditor } from "#lib/state/tasks/build-task-editor.ts";
import { createTaskFinder } from "#lib/state/tasks/task-finder.svelte.ts";
import {
	blankTaskDraft,
	defaultTaskProject,
	draftHasContent,
	epicsForProject,
	fitDraftToProjects,
	type TaskFieldValues,
	type TaskPatch,
	taskCreatePayload,
} from "#lib/tasks/fields/fields.ts";
import { appendUnique } from "#lib/tasks/relations/connections.ts";
import {
	emptyLinkDraft,
	hasLinks,
	LINK_FIELDS,
	type LinkField,
	linkLabel,
	type TaskLinkDraft,
} from "#lib/tasks/relations/links.ts";
import { CLOSED_STATUSES, type Task } from "#lib/types.ts";
import { createTaskSubmission } from "./submission.svelte.ts";

export interface TaskFormProps {
	initialProject?: string;
	initialEpic?: string | null;
	initialScope?: number | null;
	onclose: () => void;
	onopen?: (id: string) => void;
}

export function createTaskForm(props: TaskFormProps) {
	const {
		tasks,
		scopes,
		tags,
		data,
		projectData: projectDataStore,
		stats,
		draft: draftStore,
		ui,
		projects: projectStore,
	} = useBoard();
	const {
		initialProject,
		initialEpic = null,
		initialScope = null,
		onclose,
		onopen,
	} = props;

	const projects = $derived(projectStore.active);
	const epics = $derived(stats.epics);

	function blank(): TaskFieldValues {
		return blankTaskDraft(
			{ projectId: initialProject, epicId: initialEpic, scopeId: initialScope },
			projects,
		);
	}

	let draft = $state<TaskFieldValues>(blank());
	let links = $state<TaskLinkDraft>(emptyLinkDraft());
	let title = $state("");
	let keepOpen = $state(false);
	let formElement = $state<HTMLFormElement | null>(null);
	let dragging = $state(false);
	const attachmentsStore = createDraftAttachments();
	const finder = createTaskFinder(data);

	untrack(() => {
		const restored = draftStore.saved;
		if (!restored) return;
		draft = fitDraftToProjects(
			{ ...blank(), ...restored.values, tags: [...restored.values.tags] },
			projects,
			epics,
			scopes.all,
			defaultTaskProject(initialProject, projects),
		);
		title = restored.title;
		attachmentsStore.restore(restored.files ?? []);
		links = { ...emptyLinkDraft(), ...restored.links };
	});

	const projectData = $derived(projectDataStore.of(draft.project_id));
	const projectRepo = $derived(
		projects.find((project) => project.id === draft.project_id)?.repo ?? null,
	);
	const tagPicker = $derived(tags.picker(projectData?.tags ?? []));
	const epicOptions = $derived(
		epicsForProject(epics, draft.project_id, draft.epic_id),
	);
	const scopeOptions = $derived(scopes.listFor(draft.project_id));

	function openTasks(base: Task[]): Task[] {
		return base.filter((task) => !CLOSED_STATUSES.includes(task.status));
	}

	const linkCandidates = $derived(
		appendUnique(openTasks(projectData?.tasks ?? []), openTasks(finder.found)),
	);

	const pendingLinks = $derived(
		LINK_FIELDS.flatMap((field) =>
			links[field].map((target) => linkLabel(field, target)),
		),
	);

	function linkHref(id: string): string | null {
		return taskHrefFor(
			(value) =>
				linkCandidates.find((item) => item.id === value) ?? tasks.byId(value),
			id,
		);
	}

	function addLink(field: LinkField, id: string) {
		links = { ...links, [field]: [...links[field], id] };
	}

	function removeLink(field: LinkField, id: string) {
		links = { ...links, [field]: links[field].filter((item) => item !== id) };
	}

	function reset() {
		draft = {
			...blank(),
			project_id: draft.project_id,
			scope_id: draft.scope_id,
		};
		links = emptyLinkDraft();
		title = "";
		attachmentsStore.clear();
		submission.reset();
	}

	const submission = createTaskSubmission({
		tasks,
		attachments: attachmentsStore,
		values: () => draft,
		title: () => title,
		links: () => links,
		removeLink,
		payload: () => taskCreatePayload(draft, title),
		draftStore,
		keepOpen: () => keepOpen,
		onClose: onclose,
		onOpen: onopen,
		reset,
	});

	$effect(() => {
		projectDataStore.ensure(draft.project_id);
	});

	$effect(() => {
		formElement?.querySelector<HTMLInputElement>("#new-task-title")?.focus();
	});

	$effect(() => {
		const values = { ...draft, tags: [...draft.tags] };
		const snapshot = { ...links };
		if (
			submission.committed ||
			(!draftHasContent(values, title) && !hasLinks(snapshot))
		)
			return;
		draftStore.save({
			values,
			title,
			files: attachmentsStore.files,
			links: snapshot,
		});
	});

	function pickFiles(event: Event) {
		const target = event.currentTarget as HTMLInputElement;
		const picked = [...(target.files ?? [])];
		target.value = "";
		attachmentsStore.addFiles(picked);
	}

	function paste(event: ClipboardEvent) {
		const files = [...(event.clipboardData?.files ?? [])];
		if (files.length === 0) return;
		event.preventDefault();
		attachmentsStore.addFiles(files);
	}

	function onfield(patch: TaskPatch) {
		Object.assign(draft, patch);
		submission.clearError();
	}

	function onproject(projectId: string) {
		Object.assign(draft, {
			project_id: projectId,
			epic_id: null,
			scope_id: null,
		});
		submission.clearError();
	}

	async function onnewscope(name: string): Promise<number> {
		const scope = await scopes.create({
			project_id: draft.project_id,
			name,
		});
		return scope.id;
	}

	async function onunknowntag(name: string) {
		await tags.create(name);
	}

	function backToLast() {
		const last = draftStore.last;
		if (!last) return;
		onopen?.(last.id);
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		await submission.submit();
	}

	const editor = $derived(
		buildTaskEditor({
			kind: "create",
			value: draft,
			repo: projectRepo,
			epics: epicOptions,
			projects,
			scopes: scopeOptions,
			tagPicker,
			advancedOpen: ui.advanced,
			status: draft.status,
			links,
			candidates: linkCandidates,
			linkHref,
			onfield,
			onproject,
			onnewscope,
			onunknowntag,
			onerror: submission.invalidField,
			onlinkadd: addLink,
			onlinkremove: removeLink,
			onlinkopen: onclose,
			onlinksearch: finder.search,
			onadvancedchange: (value) => ui.set(value),
		}),
	);

	return {
		get draft() {
			return draft;
		},
		get links() {
			return links;
		},
		get title() {
			return title;
		},
		set title(value: string) {
			title = value;
		},
		get formElement() {
			return formElement;
		},
		set formElement(value: HTMLFormElement | null) {
			formElement = value;
		},
		get dragging() {
			return dragging;
		},
		set dragging(value: boolean) {
			dragging = value;
		},
		get keepOpen() {
			return keepOpen;
		},
		set keepOpen(value: boolean) {
			keepOpen = value;
		},
		get saving() {
			return submission.saving;
		},
		get failure() {
			return submission.failure;
		},
		get created() {
			return submission.created;
		},
		get outcome() {
			return submission.outcome;
		},
		get pendingLinks() {
			return pendingLinks;
		},
		get retryLabel() {
			return submission.retryLabel;
		},
		get editor() {
			return editor;
		},
		get attachments() {
			return attachmentsStore;
		},
		get last() {
			return draftStore.last;
		},
		get canOpen() {
			return onopen !== undefined;
		},
		cancel: submission.cancel,
		submit,
		paste,
		pickFiles,
		backToLast,
		openCreated: submission.openCreated,
	};
}

export type TaskForm = ReturnType<typeof createTaskForm>;
