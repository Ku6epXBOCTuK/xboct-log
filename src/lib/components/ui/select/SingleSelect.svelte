<script lang="ts" generics="T">
	import Select from "@ku6epxboctuk/ui-kit/components/Select.svelte";
	import { createSelect } from "@ku6epxboctuk/ui-kit/headless/select.svelte.ts";
	import type { Snippet } from "svelte";
	import ChevronDown from "~icons/lucide/chevron-down";

	interface Props {
		items: T[];
		value: T | null;
		getKey: (item: T) => string | number;
		getLabel: (item: T) => string;
		getKeywords?: (item: T) => string;
		getMeta?: (item: T) => string;
		onselect: (item: T) => void;
		placeholder?: string;
		ariaLabel?: string;
		searchable?: boolean;
		searchPlaceholder?: string;
		variant?: "filter" | "field";
		icon?: Snippet;
		class?: string;
		invalid?: boolean;
		warning?: boolean;
	}

	let {
		items,
		value,
		getKey,
		getLabel,
		getKeywords,
		getMeta,
		onselect,
		placeholder = "Select",
		ariaLabel,
		searchable = false,
		searchPlaceholder = "Search",
		variant = "filter",
		icon,
		class: className = "",
		invalid = false,
		warning = false,
	}: Props = $props();

	const select = createSelect<T>({
		items: () => items,
		getLabel: (item) => getLabel(item),
		getKeywords: (item) => getKeywords?.(item) ?? "",
		onPick: (item) => onselect(item),
	});

	const isSelected = (item: T) =>
		value !== null && getKey(item) === getKey(value);

	function metaOf(item: T | null): string {
		return item === null ? "" : (getMeta?.(item) ?? "");
	}
</script>

{#snippet trigger()}
	<button
		type="button"
		data-part="trigger"
		aria-haspopup="listbox"
		aria-expanded={select.open}
		aria-label={ariaLabel}
		onclick={() => select.toggle()}
	>
		{#if icon}
			{@render icon()}
		{/if}
		<span data-part="trigger-label">
			{value === null ? placeholder : getLabel(value)}
		</span>
		{#if metaOf(value) !== ""}
			<span data-part="trigger-meta">{metaOf(value)}</span>
		{/if}
		<span data-part="trigger-caret">
			<ChevronDown />
		</span>
	</button>
{/snippet}

{#snippet option(item: T)}
	<span data-part="option-label">{getLabel(item)}</span>
	{#if metaOf(item) !== ""}
		<span data-part="option-count">{metaOf(item)}</span>
	{/if}
{/snippet}

<Select
	{select}
	{getKey}
	{trigger}
	{option}
	{isSelected}
	{searchable}
	{searchPlaceholder}
	{variant}
	{invalid}
	{warning}
	class={className}
	listLabel={ariaLabel ?? placeholder}
/>
