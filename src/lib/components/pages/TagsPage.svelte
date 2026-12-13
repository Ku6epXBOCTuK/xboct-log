<script lang="ts">
	import TextInput from "@ku6epxboctuk/ui-kit/components/TextInput.svelte";
	import AppBar from "#lib/components/layout/AppBar.svelte";
	import TagCreateForm from "#lib/components/tags/TagCreateForm.svelte";
	import TagList from "#lib/components/tags/TagList.svelte";
	import ErrorNote from "#lib/components/ui/ErrorNote.svelte";
	import { useBoard } from "#lib/state/board.svelte.ts";
	import {
		createTagPage,
		provideTagPage,
	} from "#lib/state/tags/tag-page.svelte.ts";

	const { tags, views } = useBoard();

	const page = createTagPage(tags, views.tags);
	provideTagPage(page);

	$effect(() => {
		void page.reload();
	});
</script>

<section class="tags-page">
	<AppBar>
		{#snippet leading()}
			<h1>Tags</h1>
			<span class="muted">
				{page.activeTotal}
				active · {page.archivedTotal} archived
			</span>
		{/snippet}
	</AppBar>

	<div class="toolbar">
		<TextInput
			class="tag-filter"
			placeholder="Filter by name"
			aria-label="Filter tags by name"
			title="Filter the list by a part of the tag name"
			value={page.query}
			oninput={(event) => page.setQuery(event.currentTarget.value)}
		/>
		<TagCreateForm busy={page.isCreating()} oncreate={page.create} />
	</div>

	<p class="hint">
		Lowercase ascii, dash and underscore only, up to 20 characters. Adding a
		name that is archived restores it. Archiving keeps the tag on the tasks that
		already carry it; it only leaves the suggestions.
	</p>

	{#if page.error !== ""}
		<div class="error-wrap">
			<ErrorNote message={page.error} />
		</div>
	{/if}

	<div class="lists">
		{#if page.loaded}
			<TagList
				active={page.active}
				archived={page.archived}
				query={page.query}
			/>
		{:else}
			<p class="empty">Loading…</p>
		{/if}
	</div>

	<button
		class="refresh"
		title="Read the dictionary again"
		onclick={() => void page.reload()}
		disabled={page.isLoading()}
	>
		Reload
	</button>
</section>

<style>
	.tags-page {
		flex: 1 1 auto;
		min-width: 0;
		display: flex;
		flex-direction: column;
		height: 100%;
		overflow: auto;
		background: var(--ui-bg);
		--_page-max: 48rem;
	}

	.toolbar {
		display: flex;
		flex-wrap: wrap;
		gap: var(--ui-space-3);
		max-width: var(--_page-max);
		padding: 0 var(--app-edge-pad) var(--ui-space-2);
	}

	:global(.tag-filter) {
		flex: 1 1 14rem;
		max-width: 22rem;
	}

	.hint {
		margin: 0;
		max-width: var(--_page-max);
		padding: 0 var(--app-edge-pad) var(--ui-space-4);
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
		line-height: 1.5;
	}

	.error-wrap {
		max-width: var(--_page-max);
		margin: 0 var(--app-edge-pad) var(--ui-space-3);
	}

	.lists {
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-5);
		width: 100%;
		max-width: var(--_page-max);
		padding: 0 var(--app-edge-pad) var(--ui-space-5);
	}

	.empty {
		margin: 0;
		padding: var(--ui-space-4) var(--ui-space-2);
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-sm);
	}

	.refresh {
		align-self: flex-start;
		max-width: var(--_page-max);
		margin: 0 var(--app-edge-pad) var(--ui-space-5);
		border: 1px solid var(--ui-line);
		background: var(--ui-bg-muted);
		color: var(--ui-fg-secondary);
		border-radius: var(--ui-r-control);
		padding: var(--ui-space-1) var(--ui-space-3);
		font-size: var(--ui-fs-xs);
		cursor: pointer;
	}

	.refresh:hover {
		color: var(--ui-fg);
		background: var(--ui-hover);
	}
</style>
