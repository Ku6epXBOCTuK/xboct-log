import { createSelect } from "@ku6epxboctuk/ui-kit/headless/select.svelte.ts";
import {
	isExactTerm,
	matchesSearch,
	parseSearchQuery,
} from "#lib/tasks/query/search.ts";
import type { Task } from "#lib/types.ts";

export function taskLabel(task: Task): string {
	return `${task.id} — ${task.title}`;
}

function localMatch(task: Task, needle: string): boolean {
	const exact = parseSearchQuery(needle).filter(isExactTerm);
	if (exact.length === 0) return true;
	return matchesSearch(task, exact);
}

export function createTaskPicker(options: {
	items: () => Task[];
	value: () => string[];
	onadd: (id: string) => void;
	onsearch?: (query: string) => void;
	closeOnPick?: boolean;
}) {
	const select = createSelect<Task>({
		items: () =>
			options.items().filter((task) => !options.value().includes(task.id)),
		getLabel: taskLabel,
		getKeywords: (task) => `${task.id} ${task.title}`,
		filter: localMatch,
		closeOnPick: options.closeOnPick ?? false,
		onQuery: options.onsearch,
		onPick: (task) => {
			options.onadd(task.id);
			select.setQuery("");
		},
	});

	return {
		select,
		getKey: (task: Task) => task.id,
	};
}
