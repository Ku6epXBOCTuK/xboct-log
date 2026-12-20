<script lang="ts">
	import type { RestoreOutcome } from "#lib/types.ts";

	interface Props {
		outcome: RestoreOutcome;
		ondismiss: () => void;
	}

	let { outcome, ondismiss }: Props = $props();
</script>

<div class="result">
	<p>
		Restored {outcome.snapshot.tasks} tasks from {outcome.snapshot.projects}
		projects.
	</p>
	<p class="saved">
		The database it replaced is saved as {outcome.safety.name} in the manual
		backups.
	</p>
	<button type="button" onclick={ondismiss}>Dismiss</button>
</div>

<style>
	.result {
		margin: 0 var(--app-edge-pad) var(--ui-space-3);
		padding: var(--ui-space-3);
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-1);
		border: 1px solid var(--app-green);
		border-radius: var(--ui-r-control);
		background: var(--app-green-surface);
		color: var(--app-green-ink);
		font-size: var(--ui-fs-sm);
	}

	.result p {
		margin: 0;
	}

	.result .saved {
		font-family: var(--ui-font-mono);
		font-size: var(--ui-fs-xs);
		overflow-wrap: anywhere;
	}

	.result button {
		align-self: flex-start;
		margin-top: var(--ui-space-1);
		border: 1px solid currentColor;
		border-radius: var(--ui-r-control);
		background: transparent;
		color: inherit;
		padding: var(--ui-space-1) var(--ui-space-3);
		font: inherit;
		cursor: pointer;
	}
</style>
