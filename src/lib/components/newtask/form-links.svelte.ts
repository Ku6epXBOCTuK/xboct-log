import { taskHrefFor } from "#lib/navigation/href.ts";
import type { SavedDraft } from "#lib/state/drafts/draft.svelte.ts";
import { appendUnique } from "#lib/tasks/relations/connections.ts";
import {
	emptyLinkDraft,
	LINK_FIELDS,
	type LinkField,
	linkLabel,
	type TaskLinkDraft,
} from "#lib/tasks/relations/links.ts";
import { CLOSED_STATUSES, type Task } from "#lib/types.ts";

export interface FormLinksDeps {
	found: () => Task[];
	projectTasks: () => Task[];
	byId: (id: string) => Task | undefined;
}

export function createFormLinks(deps: FormLinksDeps) {
	let links = $state<TaskLinkDraft>(emptyLinkDraft());

	function open(tasks: Task[]): Task[] {
		return tasks.filter((task) => !CLOSED_STATUSES.includes(task.status));
	}

	const candidates = $derived(
		appendUnique(open(deps.projectTasks()), open(deps.found())),
	);
	const pending = $derived(
		LINK_FIELDS.flatMap((field) =>
			links[field].map((target) => linkLabel(field, target)),
		),
	);

	function href(id: string): string | null {
		return taskHrefFor(
			(value) =>
				candidates.find((item) => item.id === value) ?? deps.byId(value),
			id,
		);
	}

	function add(field: LinkField, id: string) {
		links = { ...links, [field]: [...links[field], id] };
	}

	function remove(field: LinkField, id: string) {
		links = {
			...links,
			[field]: links[field].filter((target) => target !== id),
		};
	}

	function restore(saved: SavedDraft) {
		links = { ...emptyLinkDraft(), ...saved.links };
	}

	function reset() {
		links = emptyLinkDraft();
	}

	return {
		get links() {
			return links;
		},
		get candidates() {
			return candidates;
		},
		get pending() {
			return pending;
		},
		href,
		add,
		remove,
		restore,
		reset,
	};
}

export type FormLinks = ReturnType<typeof createFormLinks>;
