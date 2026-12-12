import { openChildren } from "#lib/tasks/progress/epic-progress.ts";
import {
	hasLinks,
	type LinkField,
	type TaskLinkDraft,
} from "#lib/tasks/relations/links.ts";
import {
	CLOSED_STATUSES,
	type EpicSummary,
	INBOX_PROJECT_ID,
	type Project,
	type ProjectFilter,
	type Scope,
	type Task,
} from "#lib/types.ts";

export type TaskPatch = Partial<
	Pick<
		Task,
		| "title"
		| "description"
		| "status"
		| "priority"
		| "is_epic"
		| "epic_id"
		| "scope_id"
		| "code_path"
		| "code_symbol"
		| "tags"
		| "estimate"
		| "assignee"
		| "due_at"
		| "blocked_reason"
	>
>;

export type TaskFieldValues = Pick<
	Task,
	| "project_id"
	| "priority"
	| "is_epic"
	| "epic_id"
	| "scope_id"
	| "code_path"
	| "code_symbol"
	| "tags"
	| "estimate"
	| "assignee"
	| "due_at"
	| "description"
> &
	Partial<Pick<Task, "status" | "closed_at" | "closed_reason" | "updated_at">>;

export function defaultTaskProject(
	projectId: string | undefined,
	projects: Project[],
): string {
	if (
		projectId !== undefined &&
		projects.some((project) => project.id === projectId)
	) {
		return projectId;
	}
	if (projects.some((project) => project.id === INBOX_PROJECT_ID)) {
		return INBOX_PROJECT_ID;
	}
	return projects[0]?.id ?? "";
}

export function blankTaskDraft(
	initial: {
		projectId?: string;
		epicId: string | null;
		scopeId: number | null;
	},
	projects: Project[],
): TaskFieldValues {
	return {
		project_id: defaultTaskProject(initial.projectId, projects),
		status: "backlog",
		priority: "medium",
		is_epic: false,
		epic_id: initial.epicId,
		scope_id: initial.scopeId,
		code_path: null,
		code_symbol: null,
		tags: [],
		estimate: null,
		assignee: null,
		due_at: null,
		description: "",
	};
}

export interface TaskCreateExtras {
	attachments: { filename: string; content_base64: string }[];
	links: { field: LinkField; target: string }[];
}

export function taskCreatePayload(
	values: TaskFieldValues,
	title: string,
	extras: TaskCreateExtras = { attachments: [], links: [] },
) {
	return {
		project_id: values.project_id,
		title: title.trim(),
		description: values.description,
		status: values.status,
		priority: values.priority,
		is_epic: values.is_epic,
		epic_id: values.is_epic ? null : values.epic_id,
		scope_id: values.scope_id,
		code_path: values.code_path,
		code_symbol: values.code_symbol,
		tags: values.tags,
		estimate: values.estimate,
		assignee: values.assignee,
		due_at: values.due_at,
		attachments: extras.attachments,
		links: extras.links,
	};
}

export function validateTaskDraft(draft: { title?: string }): string | null {
	if (draft.title !== undefined && draft.title.trim() === "") {
		return "title cannot be empty";
	}

	return null;
}

export function draftHasContent(
	values: TaskFieldValues,
	title: string,
	links?: TaskLinkDraft,
): boolean {
	return (
		title.trim() !== "" ||
		(values.description ?? "").trim() !== "" ||
		values.tags.some((tag) => tag.trim() !== "") ||
		advancedFilledCount(values) > 0 ||
		(links !== undefined && hasLinks(links))
	);
}

export function fitDraftToProjects(
	values: TaskFieldValues,
	projects: Project[],
	epics: EpicSummary[],
	scopes: Scope[],
	fallbackProject: string,
): TaskFieldValues {
	const projectId = projects.some((project) => project.id === values.project_id)
		? values.project_id
		: fallbackProject;
	const kept = projectId === values.project_id;
	const epicId =
		kept &&
		!values.is_epic &&
		values.epic_id !== null &&
		epics.some(
			(epic) => epic.id === values.epic_id && epic.project_id === projectId,
		)
			? values.epic_id
			: null;
	const scopeId =
		kept &&
		values.scope_id !== null &&
		scopes.some(
			(scope) => scope.id === values.scope_id && scope.project_id === projectId,
		)
			? values.scope_id
			: null;

	return {
		...values,
		project_id: projectId,
		epic_id: epicId,
		scope_id: scopeId,
	};
}

export function advancedFilledCount(values: TaskFieldValues): number {
	let count = 0;
	if (values.estimate !== null && values.estimate !== undefined) count += 1;
	if (values.due_at !== null && values.due_at !== undefined) count += 1;
	if (values.assignee !== null && values.assignee !== undefined) count += 1;
	if (values.code_path !== null && values.code_path !== undefined) count += 1;
	if (values.code_symbol !== null && values.code_symbol !== undefined)
		count += 1;
	return count;
}

export function epicsForProject(
	epics: EpicSummary[],
	projectId: ProjectFilter,
	keepId: string | null = null,
): EpicSummary[] {
	return epics.filter((epic) => {
		if (projectId !== null && epic.project_id !== projectId) return false;
		if (epic.id === keepId) return true;
		if (!CLOSED_STATUSES.includes(epic.status)) return true;
		return openChildren(epic) > 0;
	});
}

export function siblingEpics(
	epics: EpicSummary[],
	selected: Task | null,
): EpicSummary[] {
	if (selected === null) return [];

	return epicsForProject(epics, selected.project_id, selected.epic_id).filter(
		(epic) => epic.id !== selected.id,
	);
}
