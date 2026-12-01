<script lang="ts">
	import { onMount } from "svelte";
	import SideBar from "#lib/components/layout/SideBar.svelte";
	import OfflineBanner from "#lib/components/ui/OfflineBanner.svelte";
	import UpdateBanner from "#lib/components/ui/UpdateBanner.svelte";
	import { listHref, taskHref } from "#lib/navigation/href.ts";
	import { parsePath, taskPath } from "#lib/navigation/paths.ts";
	import { createBoard, provideBoard } from "#lib/state/board.svelte.ts";
	import { goto } from "$app/navigation";
	import { page } from "$app/state";
	import "@fontsource/ibm-plex-sans/400.css";
	import "@fontsource/ibm-plex-sans/500.css";
	import "@fontsource/ibm-plex-sans/600.css";
	import "@fontsource/ibm-plex-mono/400.css";
	import "@ku6epxboctuk/ui-kit/tokens.css";
	import "../styles/ui-kit-overrides.css";
	import "../app.css";
	import "../kanban.css";
	import type { LayoutProps } from "./$types";

	let { children }: LayoutProps = $props();

	const requestedTheme = page.url.searchParams.get("theme");
	const board = createBoard({
		project: parsePath(page.url.pathname).project,
		theme:
			requestedTheme === "light" || requestedTheme === "dark"
				? requestedTheme
				: null,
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

	onMount(() => {
		function handleKeydown(event: KeyboardEvent) {
			if (event.ctrlKey && event.key === "Tab") {
				event.preventDefault();
				window.parent.postMessage(
					{
						type: event.shiftKey ? "xboct-log:prev-tab" : "xboct-log:next-tab",
					},
					"*",
				);
			}
		}
		window.addEventListener("keydown", handleKeydown);
		return () => window.removeEventListener("keydown", handleKeydown);
	});
</script>

<main class={`app-shell ${board.theme.themeClass}`}>
	<SideBar />

	{@render children()}
</main>

<UpdateBanner />
<OfflineBanner />

<style>
	.app-shell {
		display: flex;
		height: 100dvh;
		overflow: hidden;
		background: var(--background);
	}
</style>
