<script lang="ts">
	import type { Snippet } from "svelte";
	import { reloadApp } from "#lib/reload.ts";
	import { useBoard } from "#lib/state/board.svelte.ts";
	import IconButton from "@ku6epxboctuk/ui-kit/components/IconButton.svelte";
	import Moon from "~icons/lucide/moon";
	import RefreshCw from "~icons/lucide/refresh-cw";
	import Sun from "~icons/lucide/sun";
	import BackendBadge from "./BackendBadge.svelte";

	interface Props {
		leading?: Snippet;
	}

	let { leading }: Props = $props();

	const { theme } = useBoard();
</script>

<header class="app-bar">
	<div class="leading">
		{@render leading?.()}
	</div>
	<div class="actions" data-bar="actions">
		<BackendBadge />
		<IconButton
			label={theme.appearance === "light"
				? "Switch to dark theme"
				: "Switch to light theme"}
			size="md"
			onclick={theme.toggle}
		>
			{#if theme.appearance === "light"}
				<Moon />
			{:else}
				<Sun />
			{/if}
		</IconButton>
		<IconButton label="Reload" size="md" data-role="reload" onclick={reloadApp}>
			<RefreshCw />
		</IconButton>
	</div>
</header>

<style>
	.app-bar {
		flex: none;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--ui-space-4);
		padding: var(--ui-space-2) var(--app-edge-pad);
		border-bottom: 1px solid var(--ui-line);
		background: var(--ui-bg);
	}

	.leading {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: var(--ui-space-3);
		min-width: 0;
	}

	.actions {
		flex: none;
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
	}

	.app-bar :global(h1) {
		margin: 0;
		font-size: var(--ui-fs-xl);
		line-height: 1.1;
		letter-spacing: -0.02em;
	}

	.app-bar :global(.muted) {
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-sm);
		font-variant-numeric: tabular-nums;
	}

	@media (max-width: 560px) {
		.app-bar :global(h1) {
			font-size: var(--ui-fs-xl);
		}
	}
</style>
