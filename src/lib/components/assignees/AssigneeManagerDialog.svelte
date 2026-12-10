<script lang="ts">
	import Button from "@ku6epxboctuk/ui-kit/components/Button.svelte";
	import IconButton from "@ku6epxboctuk/ui-kit/components/IconButton.svelte";
	import Modal from "@ku6epxboctuk/ui-kit/components/Modal.svelte";
	import TextInput from "@ku6epxboctuk/ui-kit/components/TextInput.svelte";
	import ErrorNote from "#lib/components/ui/ErrorNote.svelte";
	import { useBoard } from "#lib/state/board.svelte.ts";
	import { messageOf } from "#lib/tasks/presentation/display.ts";
	import Trash2 from "~icons/lucide/trash-2";

	interface Props {
		open: boolean;
		onclose: () => void;
	}

	let { open, onclose }: Props = $props();
	const { assignees } = useBoard();

	let name = $state("");
	let drafts = $state<Record<string, string>>({});
	let confirming = $state<string | null>(null);
	let failure = $state<string | null>(null);
	let saving = $state(false);

	async function run(action: () => Promise<unknown>) {
		saving = true;
		failure = null;
		try {
			await action();
			drafts = {};
			confirming = null;
			name = "";
		} catch (error) {
			failure = messageOf(error);
		} finally {
			saving = false;
		}
	}

	function create(event: SubmitEvent) {
		event.preventDefault();
		const clean = name.trim();
		if (clean === "") {
			failure = "name is empty";
			return;
		}
		void run(() => assignees.create(clean));
	}

	function rename(original: string, event: Event) {
		const next = (event.currentTarget as HTMLInputElement).value.trim();
		if (next === "" || next === original) return;
		void run(() => assignees.rename(original, next));
	}

	function remove(original: string) {
		void run(() => assignees.remove(original));
	}
</script>

<Modal {open} title="Assignees" {onclose}>
	<div class="assignee-manager">
		<p class="hint">
			Manage the people you can assign to tasks. Renaming updates every task;
			deleting unassigns them.
		</p>

		<ul class="assignee-list">
			{#each assignees.all as record (record.name)}
				<li class="assignee-item">
					<TextInput
						value={drafts[record.name] ?? record.name}
						data-role="assignee-name"
						aria-label={`Rename ${record.name}`}
						oninput={(event) =>
							(drafts = {
								...drafts,
								[record.name]: event.currentTarget.value,
							})}
						onchange={(event) => rename(record.name, event)}
					/>
					<span class="assignee-count">{record.tasks}</span>
					{#if confirming === record.name}
						<Button
							variant="danger"
							type="button"
							disabled={saving}
							onclick={() => remove(record.name)}
						>
							Confirm
						</Button>
						<Button type="button" onclick={() => (confirming = null)}>
							Cancel
						</Button>
					{:else}
						<IconButton
							label={`Delete ${record.name}`}
							onclick={() => (confirming = record.name)}
						>
							<Trash2 />
						</IconButton>
					{/if}
				</li>
			{/each}
		</ul>

		<form class="assignee-create" onsubmit={create}>
			<TextInput
				bind:value={name}
				placeholder="New assignee"
				aria-label="New assignee name"
			/>
			<Button variant="primary" type="submit" disabled={saving}> Add </Button>
			<Button type="button" onclick={onclose}>Close</Button>
		</form>

		<ErrorNote message={failure} />
	</div>
</Modal>

<style>
	.assignee-manager {
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-4);
	}

	.hint {
		margin: 0;
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
		line-height: 1.5;
	}

	.assignee-list {
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-2);
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.assignee-item {
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
	}

	.assignee-count {
		min-width: 2rem;
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
		text-align: right;
	}

	.assignee-create {
		display: flex;
		gap: var(--ui-space-2);
	}
</style>
