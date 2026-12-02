<script lang="ts">
	import { getTaskRevisions } from "#lib/api/tasks/revisions.ts";
	import { useBoard } from "#lib/state/board.svelte.ts";
	import { formatDateTime } from "#lib/tasks/presentation/display.ts";
	import type { Task, TaskRevision } from "#lib/types.ts";

	interface Props {
		task: Task;
		limit?: number;
	}

	let { task, limit = 50 }: Props = $props();
	const { data } = useBoard();

	let items = $state<TaskRevision[]>([]);
	let total = $state(0);
	let failed = $state(false);

	$effect(() => {
		const key = `${task.id}:${task.updated_at}`;
		void load(task.id, key);
	});

	async function load(id: string, key: string) {
		try {
			await data.load(
				`revisions:${id}:${key}`,
				() => getTaskRevisions({ task_id: id, limit }),
				(result) => {
					items = result.items;
					total = result.total;
					failed = false;
				},
				true,
			);
		} catch {
			failed = true;
		}
	}
</script>

<div class="revisions">
	{#if failed}
		<p class="revisions-empty">Previous versions are unavailable</p>
	{:else if items.length === 0}
		<p class="revisions-empty">No previous versions</p>
	{:else}
		<div class="revision-list">
			{#each items as revision (revision.id)}
				<details class="revision">
					<summary>
						<span class="field">{revision.field}</span>
						<span class="when">{formatDateTime(revision.created_at)}</span>
					</summary>
					<pre>{revision.body}</pre>
				</details>
			{/each}
		</div>
		{#if total > items.length}
			<p class="revisions-note">Showing {items.length} of {total} versions</p>
		{/if}
	{/if}
</div>

<style>
	.revisions {
		min-width: 0;
	}

	.revisions-empty {
		margin: 0;
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-sm);
	}

	.revision-list {
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-2);
	}

	.revision {
		border: 1px solid var(--ui-line);
		border-radius: var(--ui-r-control);
		background: var(--ui-field);
		padding: var(--ui-space-2) var(--ui-space-3);
	}

	.revision summary {
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
		cursor: pointer;
		font-size: var(--ui-fs-sm);
		color: var(--ui-fg-secondary);
	}

	.field {
		border: 1px solid var(--ui-line);
		border-radius: var(--ui-r-chip);
		padding: 0 var(--ui-space-2);
		font-size: var(--ui-fs-xs);
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--ui-fg-muted);
	}

	.when {
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
		font-variant-numeric: tabular-nums;
	}

	.revision pre {
		margin: var(--ui-space-2) 0 0;
		padding: var(--ui-space-2);
		border-radius: var(--ui-r-chip);
		background: var(--ui-bg-muted);
		font-family: var(--ui-font-mono);
		font-size: var(--ui-fs-xs);
		line-height: 1.5;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}

	.revisions-note {
		margin: var(--ui-space-2) 0 0;
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
	}
</style>
