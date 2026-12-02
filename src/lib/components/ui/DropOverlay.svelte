<script lang="ts">
	import Upload from "~icons/lucide/upload";

	interface Props {
		z?: number;
	}

	let { z = 10 }: Props = $props();
</script>

<div class="drop-overlay" style:z-index={z} aria-hidden="true">
	<Upload />
	<span>Drop files to attach</span>
</div>

<style>
	.drop-overlay {
		position: absolute;
		inset: 0;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: var(--ui-space-3);
		border: 2px dashed var(--ui-accent);
		border-radius: var(--ui-r-control);
		background: color-mix(in oklch, var(--ui-surface) 82%, transparent);
		color: var(--ui-fg-secondary);
		font-size: var(--ui-fs-lg);
		font-weight: 600;
		pointer-events: none;
	}

	.drop-overlay :global(svg) {
		width: 2rem;
		height: 2rem;
		color: var(--ui-accent);
	}
</style>
