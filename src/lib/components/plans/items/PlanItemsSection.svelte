<script lang="ts">
	import EmptyState from "@ku6epxboctuk/ui-kit/components/EmptyState.svelte";
	import Label from "@ku6epxboctuk/ui-kit/components/Label.svelte";
	import List from "@ku6epxboctuk/ui-kit/components/List.svelte";
	import Notice from "@ku6epxboctuk/ui-kit/components/Notice.svelte";
	import SectionTitle from "@ku6epxboctuk/ui-kit/components/SectionTitle.svelte";
	import PlanItemCard from "#lib/components/plans/items/PlanItemCard.svelte";
	import TaskAddPicker from "#lib/components/plans/items/TaskAddPicker.svelte";
	import type { PlanStore } from "#lib/state/plans/plans.svelte.ts";

	interface Props {
		store: PlanStore;
		planId: string;
	}

	let { store, planId }: Props = $props();
</script>

<div class="section-head">
	<SectionTitle level={3} mono>Items</SectionTitle>
	<span class="drag-hint"><Label>Drag to reorder</Label></span>
</div>

<TaskAddPicker
	items={store.candidates}
	value={store.items.map((item) => item.id)}
	onadd={(ids) => void store.addItems(planId, ids)}
/>

{#if store.itemFailed}
	<Notice tone="danger" variant="inline" size="sm"
		>Could not change the plan items</Notice
	>
{/if}

{#if store.items.length === 0}
	<EmptyState>No items in this plan</EmptyState>
{:else}
	{#if store.reorderFailed}
		<Notice tone="danger" variant="inline" size="sm"
			>Could not save the new order</Notice
		>
	{/if}
	<List>
		{#each store.items as item (item.id)}
			<PlanItemCard
				{store}
				{planId}
				{item}
				onremove={() => void store.removeItem(planId, item.id)}
			/>
		{/each}
	</List>
{/if}

{#if store.notesFailed}
	<Notice tone="danger" variant="inline" size="sm"
		>Could not save the note</Notice
	>
{/if}

{#if store.revisionsFailed}
	<Notice tone="danger" variant="inline" size="sm"
		>Could not load note history</Notice
	>
{/if}

<style>
	.section-head {
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
		margin: var(--ui-space-5) 0 var(--ui-space-2);
	}

	.drag-hint {
		margin-left: auto;
	}
</style>
