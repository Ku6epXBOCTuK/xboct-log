<script lang="ts">
	import { CONTEXT_COLUMNS } from "#lib/activity/context-fields.ts";
	import { activityOpLabel } from "#lib/activity/labels.ts";
	import type { ActivityRowItem } from "#lib/activity/rows.ts";
	import ActivityFields from "#lib/components/activity/ActivityFields.svelte";
	import ActivitySource from "#lib/components/activity/ActivitySource.svelte";
	import { formatDateTime } from "#lib/tasks/presentation/display.ts";

	interface Props {
		item: ActivityRowItem;
		showEntity: boolean;
	}

	let { item, showEntity }: Props = $props();
</script>

<tr>
	<td class="when">{formatDateTime(item.ts)}</td>
	{#each CONTEXT_COLUMNS as column (column.field)}
		{#if column.field === "source"}
			<td>
				<ActivitySource source={item.source} client={item.client} />
			</td>
		{:else}
			<td class={column.field}>{column.display.value(item) ?? ""}</td>
		{/if}
	{/each}
	<td class="op">
		{activityOpLabel(item.op)}
	</td>
	{#if showEntity}
		<td class="entity">
			<span class="entity-type">{item.entity}</span>
			<span class="entity-id">{item.entity_id}</span>
		</td>
	{/if}
	<td class="fields">
		<ActivityFields changes={item.changes} fields={item.fields} />
	</td>
</tr>

<style>
	td {
		padding: var(--ui-space-2) var(--ui-space-3);
		border-bottom: 1px solid var(--ui-line);
		font-size: var(--ui-fs-sm);
		vertical-align: top;
	}

	.when {
		color: var(--ui-fg-muted);
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}

	.op {
		white-space: nowrap;
	}

	.entity {
		white-space: nowrap;
	}

	.entity-type {
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
		text-transform: uppercase;
		letter-spacing: 0.04em;
		margin-right: var(--ui-space-2);
	}

	.entity-id {
		font-family: var(--ui-font-mono);
		font-size: var(--ui-fs-xs);
	}

	.fields {
		display: flex;
		flex-wrap: wrap;
		gap: var(--ui-space-1);
	}
</style>
