<script lang="ts">
	import Chip from "@ku6epxboctuk/ui-kit/components/Chip.svelte";
	import Select from "@ku6epxboctuk/ui-kit/components/Select.svelte";
	import {
		createTaskPicker,
		taskLabel,
	} from "#lib/components/ui/select/task-picker.ts";
	import type { Task } from "#lib/types.ts";
	import Plus from "~icons/lucide/plus";

	interface Props {
		items: Task[];
		value: string[];
		onadd: (id: string) => void;
		onremove: (id: string) => void;
		href?: (id: string) => string | null;
		onlink?: (id: string) => void;
		onsearch?: (query: string) => void;
		unavailable?: (id: string) => string | null;
		placeholder?: string;
		ariaLabel?: string;
		variant?: "filter" | "field";
		class?: string;
	}

	let {
		items,
		value,
		onadd,
		onremove,
		href,
		onlink,
		onsearch,
		unavailable,
		placeholder = "Add task",
		ariaLabel = "Tasks",
		variant = "field",
		class: className = "",
	}: Props = $props();

	const picker = createTaskPicker({
		items: () => items,
		value: () => value,
		onadd: (id) => onadd(id),
		onsearch: (query) => onsearch?.(query),
	});
	const uid = $props.id();
	const listId = `${uid}-list`;
</script>

{#snippet trigger()}
	<div class="task-trigger" data-part="trigger" role="presentation">
		{#each value as id (id)}
			{@const hint = unavailable?.(id) ?? null}
			{@const target = hint === null ? (href?.(id) ?? null) : null}
			<Chip
				unavailable={hint !== null}
				hint={hint ?? undefined}
				removeLabel={`Remove ${id}`}
				onremove={() => onremove(id)}
			>
				{#if target !== null}
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- href comes from taskHref(), which resolves the task route -->
					<a href={target} onclick={() => onlink?.(id)}>{id}</a>
				{:else}
					{id}
				{/if}
			</Chip>
		{/each}
		<button
			type="button"
			class="task-add"
			aria-label={placeholder}
			onclick={() => picker.select.toggle()}
		>
			<Plus />
		</button>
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
	{variant}
	class={className}
	multiselect
	listLabel={ariaLabel}
	{listId}
	emptyLabel="No tasks left"
/>

<style>
	.task-trigger {
		flex-wrap: wrap;
		gap: var(--ui-space-1);
		padding: var(--ui-space-1) var(--ui-space-2);
		cursor: default;
	}

	.task-add {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 1.5rem;
		height: 1.5rem;
		border: 1px dashed var(--ui-line-strong);
		border-radius: var(--ui-r-chip);
		background: transparent;
		color: var(--ui-fg-muted);
		cursor: pointer;
	}

	.task-add:hover {
		color: var(--ui-fg);
		border-color: var(--ui-accent);
	}

	.task-add :global(svg) {
		width: 0.875rem;
		height: 0.875rem;
	}
</style>
