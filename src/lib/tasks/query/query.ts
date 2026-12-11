import type { Filters } from "#lib/state/ui/filters.svelte.ts";
import { parseSearchQuery } from "#lib/tasks/query/search.ts";
import type { SortOrder, TaskSortKey } from "#lib/tasks/query/sort.ts";
import type { Priority, Status } from "#lib/types.ts";

export interface TaskQueryArgs {
	project_id?: string;
	project_archived?: boolean;
	status?: Status[];
	priority?: Priority[];
	tag?: string[];
	is_epic?: boolean;
	epic_id?: string;
	scope_id?: number | null;
	has_epic?: boolean;
	q?: string;
	number_exact?: number[];
	id_exact?: string[];
	sort: TaskSortKey;
	order: SortOrder;
	page: number;
}

function isExactOnly(input: string): boolean {
	const terms = parseSearchQuery(input);
	return terms.length > 0 && terms.every((term) => term.kind !== "text");
}

function addSearch(
	args: TaskQueryArgs,
	input: string,
	exactOnly: boolean,
	projectPrefix?: string,
): void {
	const terms = parseSearchQuery(input);
	const text = terms.flatMap((term) =>
		term.kind === "text" ? [term.text] : [],
	);
	const numbers = terms.flatMap((term) =>
		term.kind === "number" ? [term.number] : [],
	);
	const ids = terms.flatMap((term) => (term.kind === "id" ? [term.id] : []));

	if (exactOnly && projectPrefix !== undefined) {
		ids.push(...numbers.map((number) => `${projectPrefix}-${number}`));
	} else if (numbers.length > 0) {
		args.number_exact = numbers;
	}

	if (text.length > 0) args.q = text.join(" ");
	if (ids.length > 0) args.id_exact = ids;
}

export function buildTaskQuery(
	filters: Filters,
	page = filters.page,
	projectPrefix?: string,
): TaskQueryArgs {
	const args: TaskQueryArgs = {
		sort: filters.sortKey,
		order: filters.sortOrder,
		page,
	};

	const exactOnly = isExactOnly(filters.query);

	if (!exactOnly) {
		if (filters.activeProject !== null) {
			args.project_id = filters.activeProject;
		} else {
			args.project_archived = false;
		}

		args.status = [...filters.statuses];

		if (filters.priority !== "all") {
			args.priority = [filters.priority];
		}

		if (filters.epic === "none") {
			args.has_epic = false;
		} else if (filters.epic === "only") {
			args.is_epic = true;
		} else if (filters.epic === "inside") {
			args.has_epic = true;
		} else if (filters.epic !== "any") {
			args.epic_id = filters.epic;
		}

		if (filters.scope === "none") {
			args.scope_id = null;
		} else if (typeof filters.scope === "number") {
			args.scope_id = filters.scope;
		}

		if (filters.selectedTags.length > 0) {
			args.tag = [...filters.selectedTags];
		}
	}

	addSearch(args, filters.query, exactOnly, projectPrefix);

	return args;
}
