<script lang="ts">
	import { useBoard } from "#lib/state/board.svelte.ts";

	const { health } = useBoard();

	const lastSeen = $derived(
		health.lastOkAt === null
			? ""
			: `last answer ${new Date(health.lastOkAt).toLocaleTimeString()}`,
	);
</script>

{#if health.state === "offline"}
	<div class="offline-banner" role="alert">
		<span class="headline">Backend unreachable. Changes are not saved.</span>
		{#if lastSeen !== ""}
			<span class="seen">{lastSeen}</span>
		{/if}
		<button type="button" onclick={() => void health.check()}>Retry now</button>
	</div>
{/if}

<style>
	.offline-banner {
		position: fixed;
		top: var(--ui-space-3);
		left: 50%;
		translate: -50% 0;
		z-index: 30;
		max-width: calc(100vw - var(--ui-space-5));
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
		padding: var(--ui-space-2) var(--ui-space-3);
		border: 1px solid var(--ui-accent);
		border-radius: var(--ui-r-panel);
		background: var(--ui-danger-surface);
		color: var(--ui-accent-ink);
		font-size: var(--ui-fs-sm);
		font-weight: 500;
		box-shadow: 0 0.75rem 2rem rgb(0 0 0 / 0.35);
		animation: drop 0.18s ease-out;
	}

	.headline {
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}

	.seen {
		flex: none;
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
		font-variant-numeric: tabular-nums;
	}

	.offline-banner button {
		flex: none;
		min-height: var(--ui-control-h-sm);
		padding: 0 var(--ui-space-3);
		border: 1px solid transparent;
		border-radius: var(--ui-r-control);
		background: var(--ui-accent);
		color: var(--ui-on-accent);
		font: inherit;
		font-weight: 500;
		cursor: pointer;
	}

	.offline-banner button:hover {
		background: color-mix(in oklch, var(--ui-accent) 88%, var(--ui-on-accent));
	}

	@keyframes drop {
		from {
			opacity: 0;
			translate: -50% -0.5rem;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.offline-banner {
			animation: none;
		}
	}
</style>
