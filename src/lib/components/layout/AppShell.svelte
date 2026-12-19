<script lang="ts">
	import type { Snippet } from "svelte";
	import type { AuthState } from "#lib/api/auth/session.ts";
	import SideBar from "#lib/components/layout/SideBar.svelte";
	import OfflineBanner from "#lib/components/ui/OfflineBanner.svelte";
	import UpdateBanner from "#lib/components/ui/UpdateBanner.svelte";
	import { listHref, taskHref } from "#lib/navigation/href.ts";
	import { parsePath, taskPath } from "#lib/navigation/paths.ts";
	import { createBoard, provideBoard } from "#lib/state/board.svelte.ts";
	import { goto } from "$app/navigation";
	import { page } from "$app/state";

	let { auth, children }: { auth: AuthState; children: Snippet } = $props();

	const requestedTheme = page.url.searchParams.get("theme");
	const board = createBoard({
		project: parsePath(page.url.pathname).project,
		theme:
			requestedTheme === "light" || requestedTheme === "dark"
				? requestedTheme
				: null,
		origin: page.data.auth.origin,
	});

	provideBoard(board);

	$effect(() => {
		document.documentElement.dataset.uiMode = board.theme.appearance;
	});

	$effect(() => {
		const stop = board.start();
		return stop;
	});

	$effect(() => {
		const id = parsePath(page.url.pathname).taskId?.toUpperCase() ?? null;
		board.selection.select(id);
	});

	$effect(() => {
		const id = parsePath(page.url.pathname).taskId?.toUpperCase();
		if (id === undefined) return;
		void board.tasks.pin([id]);
	});

	$effect(() => {
		const location = parsePath(page.url.pathname);
		const id = location.taskId?.toUpperCase();
		if (id === undefined || !board.tasks.isAbsent(id)) return;
		const target = listHref("tasks", location.project);
		void goto(target, { replace: true });
	});

	$effect(() => {
		const location = parsePath(page.url.pathname);
		const id = location.taskId?.toUpperCase();
		if (id === undefined) return;
		const task = board.tasks.byId(id);
		if (task === undefined) return;
		if (taskPath(task.project_id, task.id) === page.url.pathname) return;
		const target = taskHref(task.project_id, task.id);
		void goto(target, { replace: true });
	});
</script>

<main class={`app-shell ${board.theme.themeClass}`}>
	<SideBar {auth} />

	{@render children()}
</main>

<UpdateBanner />
<OfflineBanner />

<style>
	.app-shell {
		display: flex;
		height: 100dvh;
		overflow: hidden;
		background: var(--ui-bg);
	}
</style>
