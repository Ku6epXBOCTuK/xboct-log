<script lang="ts">
	import type { TextRevision } from "#lib/api/plans/documents.ts";

	interface Props {
		revisions: TextRevision[];
	}

	let { revisions }: Props = $props();
</script>

<h3>Previous versions</h3>
{#if revisions.length === 0}
	<p class="empty">No previous versions</p>
{:else}
	{#each revisions as revision (revision.id)}
		<details class="revision">
			<summary>{revision.created_at} · {revision.field}</summary>
			<pre>{revision.body}</pre>
		</details>
	{/each}
{/if}

<style>
	h3 {
		margin: var(--ui-space-5) 0 var(--ui-space-2);
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-sm);
		text-transform: uppercase;
	}

	.empty {
		padding: var(--ui-space-4) var(--app-edge-pad);
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-sm);
	}

	.revision {
		padding: var(--ui-space-2) 0;
		border-bottom: 1px solid var(--ui-line);
		font-size: var(--ui-fs-sm);
	}

	.revision pre {
		white-space: pre-wrap;
	}
</style>
