<script lang="ts">
	import { onMount } from "svelte";
	import AppShell from "#lib/components/layout/AppShell.svelte";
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

	let { data, children }: LayoutProps = $props();

	const standalone = $derived(
		page.url.pathname === "/login" || page.url.pathname === "/oauth/consent",
	);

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

{#if standalone}
	{@render children()}
{:else}
	<AppShell auth={data.auth} {children} />
{/if}
