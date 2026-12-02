<script lang="ts">
	import TextInput from "@ku6epxboctuk/ui-kit/components/TextInput.svelte";
	import { isTypingTarget, matchesHotkey } from "#lib/hotkeys/hotkeys.ts";
	import { createDebouncedValue } from "#lib/state/ui/debounce.svelte.ts";
	import Search from "~icons/lucide/search";
	import X from "~icons/lucide/x";

	interface Props {
		value: string;
		oninput: (value: string) => void;
		onclear?: () => void;
		label?: string;
		placeholder?: string;
	}

	let {
		value,
		oninput,
		onclear,
		label = "Search tasks",
		placeholder = "Search: text, ID, =29, =LOG-29",
	}: Props = $props();

	let input = $state<HTMLInputElement | undefined>();
	const search = createDebouncedValue("");
	let lastEmitted = "";
	let lastValue = "";

	$effect(() => {
		if (value === lastValue) return;
		lastValue = value;
		lastEmitted = value;
		search.apply(value);
	});

	$effect(() => {
		const next = search.applied;
		if (next === lastEmitted) return;
		lastEmitted = next;
		oninput(next);
	});

	$effect(() => () => search.cancel());

	function clear() {
		search.apply("");
		lastEmitted = "";
		onclear?.();
	}

	function onkeydown(event: KeyboardEvent) {
		if (!matchesHotkey(event, "/")) return;
		if (isTypingTarget(event.target)) return;
		event.preventDefault();
		input?.focus();
		input?.select();
	}
</script>

<svelte:window {onkeydown} />

<div class="search-wrap">
	<TextInput
		size="lg"
		bind:element={input}
		value={search.value}
		oninput={(event) => search.set(event.currentTarget.value)}
		{placeholder}
		aria-label={label}
	>
		{#snippet start()}
			<span class="search-icon"><Search /></span>
		{/snippet}
		{#snippet end()}
			{#if search.value !== "" && onclear}
				<button class="clear-button" onclick={clear} aria-label="Clear search">
					<X />
				</button>
			{:else}
				<kbd>/</kbd>
			{/if}
		{/snippet}
	</TextInput>
</div>

<style>
	.search-wrap {
		position: relative;
		display: flex;
		align-items: center;
	}

	.search-icon {
		display: inline-flex;
		width: 1rem;
		color: var(--ui-fg-muted);
		pointer-events: none;
	}

	.search-wrap kbd {
		border: 1px solid var(--ui-line);
		color: var(--ui-fg-muted);
		border-radius: var(--ui-r-chip);
		padding: 0 var(--ui-space-1);
		font-size: var(--ui-fs-xs);
		line-height: 1.35rem;
	}

	.clear-button {
		display: grid;
		place-items: center;
		width: var(--ui-control-h-sm);
		height: var(--ui-control-h-sm);
		border: 0;
		background: transparent;
		color: var(--ui-fg-muted);
		border-radius: var(--ui-r-chip);
		cursor: pointer;
	}

	.clear-button:hover {
		color: var(--ui-fg);
		background: var(--ui-hover);
	}

	.clear-button :global(svg) {
		position: static;
		width: 0.875rem;
		height: 0.875rem;
		color: inherit;
	}
</style>
