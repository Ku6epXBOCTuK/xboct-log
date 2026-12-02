<script lang="ts">
	import SlidersHorizontal from "~icons/lucide/sliders-horizontal";

	interface Props {
		total: number;
		onclear?: () => void;
		onnew?: () => void;
	}

	let { total, onclear, onnew }: Props = $props();
</script>

<div class="empty-state">
	<SlidersHorizontal />
	<p>{total === 0 ? "No tasks yet." : "No tasks match these filters."}</p>
	<div class="empty-actions">
		{#if total > 0}
			<button onclick={onclear}>Reset filters</button>
		{/if}
		<button onclick={onnew}>New task</button>
	</div>
</div>

<style>
	.empty-state {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: var(--ui-space-3);
		padding: var(--ui-space-7) var(--ui-space-5);
		color: var(--ui-fg-muted);
		text-align: center;
	}

	.empty-state :global(svg) {
		width: 1.5rem;
		height: 1.5rem;
	}

	.empty-state button {
		background: transparent;
		border: 1px solid var(--ui-line-strong);
		color: var(--ui-fg-secondary);
		padding: 0 var(--ui-space-3);
		min-height: var(--ui-control-h-md);
		border-radius: var(--ui-r-control);
		font-size: var(--ui-fs-sm);
	}

	.empty-state button:hover {
		background: var(--ui-hover);
		color: var(--ui-fg);
	}

	.empty-actions {
		display: flex;
		gap: var(--ui-space-2);
	}
</style>
