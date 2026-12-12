<script lang="ts">
	import Button from "@ku6epxboctuk/ui-kit/components/Button.svelte";
	import TextArea from "@ku6epxboctuk/ui-kit/components/TextArea.svelte";
	import type { PlanNote } from "#lib/api/plans/plans.ts";
	import type { PlanStore } from "#lib/state/plans/plans.svelte.ts";

	interface Props {
		store: PlanStore;
		note: PlanNote;
		historyOpen: boolean;
	}

	let { store, note, historyOpen }: Props = $props();
	const edit = $derived(store.noteEdit);
	const editing = $derived(edit !== null && edit.noteId === note.id);
	const deleted = $derived(note.deleted_at !== null);
	const noteWrite = $derived(editing ? store.noteWrite : null);

	function save(): void {
		void store.editNote();
	}
</script>

<div
	class="note"
	class:note-deleted={deleted}
	class:editing
	data-state={editing ? "editing" : undefined}
>
	{#if editing && !deleted}
		<TextArea
			aria-label="Edit note"
			value={edit?.draft ?? ""}
			oninput={(event) => store.setEditDraft(event.currentTarget.value)}
		/>
		<div class="note-actions">
			<Button type="button" onclick={save}>Save</Button>
			<Button type="button" onclick={() => store.cancelEditNote()}
				>Cancel</Button
			>
		</div>
		{#if noteWrite === "stale"}
			<p class="item-error">
				The note changed elsewhere. Your text is kept. Check the current value
				and save again.
			</p>
		{:else if noteWrite === "failed"}
			<p class="item-error">Could not save the note</p>
		{/if}
	{:else}
		<span class="note-dot" aria-hidden="true">•</span>
		<span class="note-body">{note.body}</span>
		<div class="note-actions">
			{#if deleted}
				<span class="item-deleted">deleted</span>
				<Button type="button" onclick={() => void store.restoreNote(note.id)}>
					Restore
				</Button>
			{:else}
				<Button type="button" onclick={() => store.startEditNote(note)}>
					Edit
				</Button>
				<Button type="button" onclick={() => void store.removeNote(note.id)}>
					Delete
				</Button>
			{/if}
			<Button type="button" onclick={() => void store.showRevisions(note.id)}>
				History
			</Button>
		</div>
	{/if}
</div>

{#if historyOpen}
	<div class="note-history">
		{#if store.revisions.length === 0}
			<span class="note-empty">No earlier text</span>
		{:else}
			{#each store.revisions as revision (revision.id)}
				<div class="revision">
					<time>{revision.created_at}</time>
					<pre>{revision.body}</pre>
				</div>
			{/each}
		{/if}
	</div>
{/if}

<style>
	.note {
		display: flex;
		align-items: baseline;
		gap: var(--ui-space-2);
		min-width: 0;
		color: var(--ui-fg-secondary);
		font-size: var(--ui-fs-xs);
	}

	.note.editing {
		align-items: flex-start;
	}

	.note-dot {
		flex: 0 0 auto;
		color: var(--ui-fg-secondary);
	}

	.note-body {
		flex: 1 1 auto;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.note-actions {
		display: flex;
		flex: 0 0 auto;
		align-items: center;
		gap: var(--ui-space-1);
		opacity: 0;
	}

	.note:hover .note-actions,
	.note:focus-within .note-actions,
	.note.editing .note-actions {
		opacity: 1;
	}

	.item-deleted {
		color: var(--ui-warning);
		font-size: var(--ui-fs-sm);
	}

	.item-error {
		margin: 0;
		color: var(--ui-danger);
		font-size: var(--ui-fs-sm);
	}

	.note-history {
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-1);
	}

	.revision {
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-1);
	}

	.revision time,
	.note-empty {
		color: var(--ui-fg-secondary);
		font-size: var(--ui-fs-xs);
	}

	pre {
		margin: 0;
		padding: var(--ui-space-2);
		border: var(--ui-line-w) solid var(--ui-line);
		background: var(--ui-panel);
		font-family: var(--ui-font-mono);
		white-space: pre-wrap;
	}
</style>
