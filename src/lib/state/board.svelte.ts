import { getContext, setContext } from "svelte";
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
}

export function createBoard(input: BoardInput) {
	const fresh = createFreshness();
	const health = createHealth({
		onRecover: () => {
			void fresh.invalidate([...ENTITIES], true);
		},
	});
	const projects = createProjectStore();
	const stats = createStatsStore();
	const tasks = createTaskStore([], 0, () =>
		fresh.invalidate(["projects", "counters"]),
	);
	const scopes = createScopeStore();
	const data = createProjectData();
	const epicProgress = createEpicProgress();
	const tags = createTagStore();
	const comments = createCommentsStore();
	const filters = createFilters(input.project);
	const theme = createTheme(input.theme);
	const draft = createDraftStore();
	const ui = createUiStore();
	const selection = createSelection(tasks);

	const loaders: Partial<Record<Entity, (force: boolean) => Promise<void>>> = {
		projects: (force) => projects.load(force),
		scopes: (force) => scopes.load(force),
		tags: (force) => tags.load(force),
	};

	async function loadWorkspace(): Promise<void> {
		await Promise.all(Object.values(loaders).map((load) => load(false)));
	}

	for (const [entity, load] of Object.entries(loaders)) {
		fresh.register(entity as Entity, () => load(true));
	}

	fresh.register("tasks", () => tasks.refresh());
	fresh.register("tasks", () => data.refresh());
	fresh.register("tasks", () => epicProgress.refresh());
	fresh.register("counters", () => stats.refresh());
	fresh.register("comments", () => comments.refresh());

	$effect.root(() => {
		$effect(() => {
			const state = parseListSearch(page.url.searchParams);
			if (!hasListSearch(state)) return;
			if (state.tags !== null) filters.setTags(state.tags);
			if (state.statuses !== null) filters.setStatuses(state.statuses);
			const search = withoutListSearch(page.url.search);
			if (search !== page.url.search) {
				const target = resolve(`${page.url.pathname}${search}` as "/tasks");
				void goto(target, { replace: true });
			}
		});

		$effect(() => {
			const { project } = parsePath(page.url.pathname);
			if (filters.activeProject === project) return;
			filters.activeProject = project;
			filters.epic = "any";
			filters.scope = "any";
		});

		$effect(() => {
			void stats.load();
		});

		$effect(() => {
			if (!projects.loaded) return;
			const prefix = projects.all.find(
				(project) => project.id === filters.activeProject,
			)?.prefix;
			void tasks.load(buildTaskQuery(filters, filters.page, prefix));
		});

		$effect(() => {
			if (!projects.loaded) return;
			const id = filters.activeProject;
			if (id === null || projects.all.some((project) => project.id === id)) {
				return;
			}
			const { category } = parsePath(page.url.pathname);
			void goto(listHref(category ?? "tasks", null), { replace: true });
		});

		$effect(() => {
			const last = tasks.pages;
			if (tasks.loading || last === 0 || filters.page <= last) return;
			filters.setPage(last);
		});

		$effect(() => {
			if (!scopes.loaded) return;
			const current = filters.scope;
			if (
				typeof current === "number" &&
				!scopes.all.some((scope) => scope.id === current)
			) {
				filters.scope = "any";
			}
		});
	});

	function start(): () => void {
		void loadWorkspace();
		const stopFresh = fresh.start();
		const stopHealth = health.start();
		return () => {
			stopFresh();
			stopHealth();
		};
	}

	function setActiveProject(projectId: ProjectFilter) {
		const { category } = parsePath(page.url.pathname);
		const target = listHref(category ?? "tasks", projectId);
		void goto(target, { replace: true });
	}

	return {
		fresh,
		health,
		tasks,
		projects,
		scopes,
		stats,
		data,
		epicProgress,
		tags,
		comments,
		filters,
		theme,
		draft,
		ui,
		selection,
		start,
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
