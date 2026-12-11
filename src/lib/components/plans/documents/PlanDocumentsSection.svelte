<script lang="ts">
	import EmptyState from "@ku6epxboctuk/ui-kit/components/EmptyState.svelte";
	import List from "@ku6epxboctuk/ui-kit/components/List.svelte";
	import Notice from "@ku6epxboctuk/ui-kit/components/Notice.svelte";
	import SectionTitle from "@ku6epxboctuk/ui-kit/components/SectionTitle.svelte";
	import PlanDocumentCard from "#lib/components/plans/documents/PlanDocumentCard.svelte";
	import PlanDocumentPicker from "#lib/components/plans/documents/PlanDocumentPicker.svelte";
	import type { PlanStore } from "#lib/state/plans/plans.svelte.ts";

	interface Props {
		store: PlanStore;
		planId: string;
	}

	let { store, planId }: Props = $props();
</script>

<div class="section-head">
	<SectionTitle level={3} mono>Documents</SectionTitle>
</div>

{#if store.documentFailed}
	<Notice tone="danger" variant="inline" size="sm"
		>Could not change the plan documents</Notice
	>
{/if}

{#if store.documentsToLink.length > 0}
	<PlanDocumentPicker {store} {planId} items={store.documentsToLink} />
{/if}

{#if store.planDocuments.length === 0}
	<EmptyState>No documents linked to this plan</EmptyState>
{:else}
	<List>
		{#each store.planDocuments as document (document.id)}
			<PlanDocumentCard {store} {planId} {document} />
		{/each}
	</List>
{/if}

<style>
	.section-head {
		margin: var(--ui-space-5) 0 var(--ui-space-2);
	}
</style>
