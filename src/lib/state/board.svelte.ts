import { getContext, setContext } from "svelte";
import { createDataLayer } from "#lib/data/data.svelte.ts";
import { listHref } from "#lib/navigation/href.ts";
import { parsePath } from "#lib/navigation/paths.ts";
import {
	hasListSearch,
	parseListSearch,
	withoutListSearch,
} from "#lib/navigation/search.ts";
import { createHealth } from "#lib/state/connection/health.svelte.ts";
import { createFreshness } from "#lib/state/connection/live.ts";
import { createDraftStore } from "#lib/state/drafts/draft.svelte.ts";
import { createTagStore } from "#lib/state/tags/tags.svelte.ts";
import { createCommentsStore } from "#lib/state/tasks/comments.svelte.ts";
import { createSelection } from "#lib/state/tasks/selection.svelte.ts";
import { createTaskStore } from "#lib/state/tasks/tasks.svelte.ts";
import { createFilters } from "#lib/state/ui/filters.svelte.ts";
import { createTheme, type ThemeName } from "#lib/state/ui/theme.svelte.ts";
import { createUiStore } from "#lib/state/ui/ui.svelte.ts";
import {
	type ActivityView,
	createViewState,
	DEFAULT_ACTIVITY_VIEW,
	DEFAULT_DELETED_VIEW,
	DEFAULT_PLAN_VIEW,
	DEFAULT_TAG_VIEW,
	type DeletedView,
	type PlanView,
	type TagView,
} from "#lib/state/ui/view.svelte.ts";
import { createAssigneeStore } from "#lib/state/workspace/assignees.svelte.ts";
import { createEpicProgress } from "#lib/state/workspace/epic-progress.svelte.ts";
import { createProjectData } from "#lib/state/workspace/project-data.svelte.ts";
import { createProjectStore } from "#lib/state/workspace/projects.svelte.ts";
import { createScopeStore } from "#lib/state/workspace/scopes.svelte.ts";
import { createStatsStore } from "#lib/state/workspace/stats.svelte.ts";
import { buildTaskQuery } from "#lib/tasks/query/query.ts";
import { ENTITIES, type Entity, type ProjectFilter } from "#lib/types.ts";
import { goto } from "$app/navigation";
import { resolve } from "$app/paths";
import { page } from "$app/state";

export interface BoardInput {
	project: ProjectFilter;
	theme: ThemeName | null;
	ready?: () => boolean;
}

function createBoardState(input: BoardInput) {
	const data = createDataLayer();
	const fresh = createFreshness();
	const health = createHealth({
		onRecover: () => {
			void fresh.invalidate([...ENTITIES], true);
		},
	});
	const projects = createProjectStore(data);
	const stats = createStatsStore(data);
	const tasks = createTaskStore(data, [], 0, () =>
		fresh.invalidate(["projects", "counters"]),
	);
	const scopes = createScopeStore(data);
	const projectData = createProjectData(data);
	const epicProgress = createEpicProgress(data);
	const tags = createTagStore(data);
	const assignees = createAssigneeStore(data);
	const comments = createCommentsStore(data);
	const filters = createFilters(input.project);
	const theme = createTheme(input.theme);
	const draft = createDraftStore();
	const ui = createUiStore();
	const selection = createSelection(tasks);
	const views = {
		plans: createViewState<PlanView>(DEFAULT_PLAN_VIEW),
		tags: createViewState<TagView>(DEFAULT_TAG_VIEW),
		activity: createViewState<ActivityView>(DEFAULT_ACTIVITY_VIEW),
		deleted: createViewState<DeletedView>(DEFAULT_DELETED_VIEW),
	};

	return {
		data,
		fresh,
		health,
		projects,
		stats,
		tasks,
		scopes,
		projectData,
		epicProgress,
		tags,
		assignees,
		comments,
		filters,
		theme,
		draft,
		ui,
		selection,
		views,
	};
}

export function createBoard(input: BoardInput) {
	let state: ReturnType<typeof createBoardState> | undefined;
	const stopEffects = $effect.root(() => {
		state = createBoardState(input);
		const s = state;

		$effect(() => {
			const parsed = parseListSearch(page.url.searchParams);
			if (!hasListSearch(parsed)) return;
			if (parsed.tags !== null) s.filters.setTags(parsed.tags);
			if (parsed.statuses !== null) s.filters.setStatuses(parsed.statuses);
			const search = withoutListSearch(page.url.search);
			if (search !== page.url.search) {
				const target = resolve(`${page.url.pathname}${search}` as "/tasks");
				void goto(target, { replace: true });
			}
		});

		$effect(() => {
			const { project } = parsePath(page.url.pathname);
			if (s.filters.activeProject === project) return;
			s.filters.activeProject = project;
			s.filters.epic = "any";
			s.filters.scope = "any";
		});

		$effect(() => {
			if (input.ready && !input.ready()) return;
			void s.stats.load();
		});

		$effect(() => {
			if (input.ready && !input.ready()) return;
			if (!s.projects.loaded) return;
			const prefix = s.projects.all.find(
				(project) => project.id === s.filters.activeProject,
			)?.prefix;
			void s.tasks.load(buildTaskQuery(s.filters, s.filters.page, prefix));
		});

		$effect(() => {
			if (!s.projects.loaded) return;
			const id = s.filters.activeProject;
			if (id === null || s.projects.all.some((project) => project.id === id)) {
				return;
			}
			const { category } = parsePath(page.url.pathname);
			void goto(listHref(category ?? "tasks", null), { replace: true });
		});

		$effect(() => {
			const last = s.tasks.pages;
			if (s.tasks.loading || last === 0 || s.filters.page <= last) return;
			s.filters.setPage(last);
		});

		$effect(() => {
			if (!s.scopes.loaded) return;
			const current = s.filters.scope;
			if (
				typeof current === "number" &&
				!s.scopes.all.some((scope) => scope.id === current)
			) {
				s.filters.scope = "any";
			}
		});
	});

	if (state === undefined) state = createBoardState(input);

	const {
		data,
		fresh,
		health,
		projects,
		stats,
		tasks,
		scopes,
		projectData,
		epicProgress,
		tags,
		assignees,
		comments,
		filters,
		theme,
		draft,
		ui,
		selection,
		views,
	} = state;

	const loaders: Partial<Record<Entity, (force: boolean) => Promise<void>>> = {
		projects: (force) => projects.load(force),
		scopes: (force) => scopes.load(force),
		tags: (force) => tags.load(force),
		assignees: (force) => assignees.load(force),
	};

	async function loadWorkspace(): Promise<void> {
		await Promise.all(Object.values(loaders).map((load) => load(false)));
	}

	for (const [entity, load] of Object.entries(loaders)) {
		fresh.register(entity as Entity, () => load(true));
	}

	fresh.register("tasks", () => tasks.refresh());
	fresh.register("tasks", () => projectData.refresh());
	fresh.register("tasks", () => epicProgress.refresh());
	fresh.register("counters", () => stats.refresh());
	fresh.register("comments", () => comments.refresh());

	const stops: Array<() => void> = [];
	let started = false;

	function dispose(): void {
		stopEffects?.();
		for (const stop of stops.splice(0)) stop();
	}

	function start(): () => void {
		if (input.ready && !input.ready()) return () => {};
		if (!started) {
			started = true;
			void loadWorkspace();
			stops.push(fresh.start(), health.start());
		}
		return dispose;
	}

	function setActiveProject(projectId: ProjectFilter) {
		const { category } = parsePath(page.url.pathname);
		const target = listHref(category ?? "tasks", projectId);
		void goto(target, { replace: true });
	}

	return {
		data,
		fresh,
		health,
		tasks,
		projects,
		scopes,
		stats,
		projectData,
		epicProgress,
		tags,
		assignees,
		comments,
		filters,
		theme,
		draft,
		ui,
		selection,
		views,
		start,
		dispose,
		setActiveProject,
	};
}

export type Board = ReturnType<typeof createBoard>;

const BOARD_KEY = Symbol("xboct-log:board");

export function provideBoard(board: Board) {
	setContext(BOARD_KEY, board);
}

export function useBoard(): Board {
	const board = getContext<Board | undefined>(BOARD_KEY);
	if (!board) {
		throw new Error("board context is not provided");
	}
	return board;
}
