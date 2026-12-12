import type { DraftStore, SavedDraft } from "#lib/state/drafts/draft.svelte.ts";
import type { TaskFieldValues } from "#lib/tasks/fields/fields.ts";
import {
	blankTaskDraft,
	defaultTaskProject,
	draftHasContent,
	fitDraftToProjects,
} from "#lib/tasks/fields/fields.ts";
import type { TaskLinkDraft } from "#lib/tasks/relations/links.ts";
import type { EpicSummary, Project, Scope } from "#lib/types.ts";

export interface FormDraftDeps {
	projects: () => Project[];
	epics: () => EpicSummary[];
	scopes: () => Scope[];
	initialProject?: string;
	initialEpic?: string | null;
	initialScope?: number | null;
	draftStore: DraftStore;
	committed: () => boolean;
	links: () => TaskLinkDraft;
	files: () => File[];
}

export function createFormDraft(deps: FormDraftDeps) {
	function blank(): TaskFieldValues {
		return blankTaskDraft(
			{
				projectId: deps.initialProject,
				epicId: deps.initialEpic ?? null,
				scopeId: deps.initialScope ?? null,
			},
			deps.projects(),
		);
	}

	let values = $state<TaskFieldValues>(blank());
	let title = $state("");

	function restore(saved: SavedDraft) {
		values = fitDraftToProjects(
			{ ...blank(), ...saved.values, tags: [...saved.values.tags] },
			deps.projects(),
			deps.epics(),
			deps.scopes(),
			defaultTaskProject(deps.initialProject, deps.projects()),
		);
		title = saved.title;
	}

	function reset() {
		values = {
			...blank(),
			project_id: values.project_id,
			scope_id: values.scope_id,
		};
		title = "";
	}

	$effect(() => {
		const snapshot = { ...values, tags: [...values.tags] };
		const links = deps.links();
		if (deps.committed() || !draftHasContent(snapshot, title, links)) return;
		deps.draftStore.save({
			values: snapshot,
			title,
			files: deps.files(),
			links: { ...links },
		});
	});

	return {
		get values() {
			return values;
		},
		get title() {
			return title;
		},
		set title(next: string) {
			title = next;
		},
		restore,
		reset,
	};
}

export type FormDraft = ReturnType<typeof createFormDraft>;
