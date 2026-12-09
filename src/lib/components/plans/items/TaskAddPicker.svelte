<script lang="ts">
	import Button from "@ku6epxboctuk/ui-kit/components/Button.svelte";
	import Select from "@ku6epxboctuk/ui-kit/components/Select.svelte";
	import TextInput from "@ku6epxboctuk/ui-kit/components/TextInput.svelte";
	import {
		createTaskPicker,
		taskLabel,
	} from "#lib/components/ui/select/task-picker.ts";
	import type { Task } from "#lib/types.ts";

	interface Props {
		items: Task[];
		value: string[];
		onadd: (ids: string[]) => void;
	}

	let { items, value, onadd }: Props = $props();
	let selected = $state<string[]>([]);

	const picker = createTaskPicker({
		items: () => items,
		value: () => [...value, ...selected],
		onadd: (id) => {
			selected = [...selected, id];
			picker.select.setQuery("");
		},
		closeOnPick: true,
	});
	const uid = $props.id();
	const listId = `${uid}-list`;

	function addSelected(): void {
		if (selected.length === 0) return;
		const ids = selected;
		selected = [];
		picker.select.hide();
		onadd(ids);
	}
</script>

{#snippet trigger()}
	<div class="add-row">
		<TextInput
			class="task-search"
			placeholder="Search tasks by id or title"
			aria-label="Search tasks by id or title"
			value={picker.select.query}
			readonly
			onclick={() => picker.select.show()}
		/>
		<Button
			data-part="trigger"
			type="button"
			aria-label="Add tasks to the plan"
			aria-controls={listId}
			aria-expanded={picker.select.open}
			aria-haspopup="listbox"
			onclick={() => picker.select.toggle()}
		>
			Add tasks
		</Button>
	</div>
{/snippet}

{#snippet option(task: Task)}
	<span data-part="option-label">{taskLabel(task)}</span>
{/snippet}

<Select
	select={picker.select}
	getKey={picker.getKey}
	{trigger}
	{option}
	searchable
	searchPlaceholder="Search tasks"
	listLabel="Plan items"
	{listId}
	emptyLabel="No tasks left"
	variant="field"
/>

{#if selected.length > 0}
	<div class="pending">
		<span>{selected.length} selected</span>
		<Button
			type="button"
			aria-label="Confirm adding tasks"
			onclick={addSelected}
		>
			Add {selected.length}
		</Button>
		<Button
			type="button"
			aria-label="Clear selected tasks"
			onclick={() => (selected = [])}
		>
			Clear
		</Button>
	</div>
{/if}

<style>
	.add-row {
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
		margin-bottom: var(--ui-space-3);
	}

	.pending {
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
		margin-bottom: var(--ui-space-3);
		color: var(--ui-fg-secondary);
		font-size: var(--ui-fs-sm);
	}

	:global(.task-search) {
		flex: 1 1 auto;
		min-width: 0;
		cursor: text;
	}
</style>
