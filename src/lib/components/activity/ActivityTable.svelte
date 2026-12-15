<script lang="ts">
	import { CONTEXT_COLUMNS } from "#lib/activity/context-fields.ts";
	import type { ActivityRowItem } from "#lib/activity/rows.ts";
	import ActivityRow from "#lib/components/activity/ActivityRow.svelte";

	interface Props {
		items: ActivityRowItem[];
		showEntity?: boolean;
	}

	let { items, showEntity = false }: Props = $props();
</script>

<table>
	<thead>
		<tr>
			<th class="when-col">When</th>
			{#each CONTEXT_COLUMNS as column (column.field)}
				<th class={`${column.field}-col`}>{column.display.title}</th>
			{/each}
			<th class="op-col">Operation</th>
			{#if showEntity}
				<th class="entity-col">Entity</th>
			{/if}
			<th>Fields</th>
		</tr>
	</thead>
	<tbody>
		{#each items as item, index (index)}
			<ActivityRow {item} {showEntity} />
		{/each}
	</tbody>
</table>

<style>
	table {
		width: 100%;
		border-collapse: collapse;
	}

	th {
		position: sticky;
		top: 0;
		z-index: 1;
		background: var(--ui-bg-muted);
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
		font-weight: 600;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		text-align: left;
		padding: var(--ui-space-2) var(--ui-space-3);
		border-bottom: 1px solid var(--ui-line);
		white-space: nowrap;
	}

	.when-col,
	.source-col,
	.actor-col,
	.op-col {
		width: 1%;
		white-space: nowrap;
	}

	.entity-col {
		width: 1%;
	}
</style>
