import { untrack } from "svelte";
import { createDraftAttachments } from "#lib/state/attachments/attachments.svelte.ts";
import { useBoard } from "#lib/state/board.svelte.ts";
import { buildTaskEditor } from "#lib/state/tasks/build-task-editor.ts";
import { createTaskFinder } from "#lib/state/tasks/task-finder.svelte.ts";
import {
	epicsForProject,
	type TaskPatch,
	taskCreatePayload,
} from "#lib/tasks/fields/fields.ts";
import { createFormDraft } from "./form-draft.svelte.ts";
import { createFormLinks } from "./form-links.svelte.ts";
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
	let formElement = $state<HTMLFormElement | null>(null);
	let dragging = $state(false);
	let keepOpen = $state(false);

	const finder = createTaskFinder(data);
	const attachmentsStore = createDraftAttachments();
	const links = createFormLinks({
		found: () => finder.found,
		projectTasks: () => projectData?.tasks ?? [],
		byId: (id) => tasks.byId(id),
	});
	const draft = createFormDraft({
		projects: () => projects,
		epics: () => epics,
		scopes: () => scopes.all,
		initialProject,
		initialEpic,
		initialScope,
		draftStore,
		committed: () => submission.committed,
		links: () => links.links,
		files: () => attachmentsStore.files,
	});

	function reset() {
		draft.reset();
		links.reset();
		attachmentsStore.clear();
		submission.reset();
	}

	const submission = createTaskSubmission({
		tasks,
		attachments: attachmentsStore,
		values: () => draft.values,
		title: () => draft.title,
		links: () => links.links,
		removeLink: links.remove,
		payload: () => taskCreatePayload(draft.values, draft.title),
		draftStore,
		keepOpen: () => keepOpen,
		onClose: onclose,
		onOpen: onopen,
		reset,
	});

	untrack(() => {
		const restored = draftStore.saved;
		if (!restored) return;
		draft.restore(restored);
		links.restore(restored);
		attachmentsStore.restore(restored.files ?? []);
	});

	const projectData = $derived(projectDataStore.of(draft.values.project_id));
	const projectRepo = $derived(
		projects.find((project) => project.id === draft.values.project_id)?.repo ??
			null,
	);
	const tagPicker = $derived(tags.picker(projectData?.tags ?? []));
	const epicOptions = $derived(
		epicsForProject(epics, draft.values.project_id, draft.values.epic_id),
	);
	const scopeOptions = $derived(scopes.listFor(draft.values.project_id));

	$effect(() => {
		projectDataStore.ensure(draft.values.project_id);
	});

	$effect(() => {
		formElement?.querySelector<HTMLInputElement>("#new-task-title")?.focus();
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
		Object.assign(draft.values, patch);
		submission.clearError();
	}

	function onproject(projectId: string) {
		Object.assign(draft.values, {
			project_id: projectId,
			epic_id: null,
			scope_id: null,
		});
		submission.clearError();
	}

	async function onnewscope(name: string): Promise<number> {
		const scope = await scopes.create({
			project_id: draft.values.project_id,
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
			value: draft.values,
			repo: projectRepo,
			epics: epicOptions,
			projects,
			scopes: scopeOptions,
			tagPicker,
			advancedOpen: ui.advanced,
			status: draft.values.status,
			links: links.links,
			candidates: links.candidates,
			linkHref: links.href,
			onfield,
			onproject,
			onnewscope,
			onunknowntag,
			onerror: submission.invalidField,
			onlinkadd: links.add,
			onlinkremove: links.remove,
			onlinkopen: onclose,
			onlinksearch: finder.search,
			onadvancedchange: (value) => ui.set(value),
		}),
	);

	return {
		get draft() {
			return draft.values;
		},
		get links() {
			return links.links;
		},
		get title() {
			return draft.title;
		},
		set title(value: string) {
			draft.title = value;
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
			return links.pending;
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
