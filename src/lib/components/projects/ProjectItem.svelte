<script lang="ts">
	import type { Snippet } from "svelte";
	import InfoPopover from "@ku6epxboctuk/ui-kit/components/InfoPopover.svelte";
	import type { CountGroups } from "#lib/tasks/presentation/counts.ts";

	interface Props {
		active: boolean;
		selection?: boolean;
		counts: CountGroups;
		onselect: () => void;
		children: Snippet;
	}

	let {
		active,
		selection = false,
		counts,
		onselect,
		children,
	}: Props = $props();

	const stats = $derived([
		["backlog", counts.backlog],
		["active", counts.active],
		["blocked", counts.blocked],
		["complete", counts.complete],
	] as const);
</script>

<button
	class={`project-item ${active ? "selected" : ""} ${selection ? "has-selection" : ""}`}
	aria-pressed={active}
	title={selection ? "Contains the selected task" : undefined}
	onclick={onselect}
>
	<span class="project-mark"></span>
	<span class="project-name"> {@render children()} </span>
	<span class="project-count-wrap">
		<InfoPopover label="Project statistics">
			{#snippet trigger({ open, toggle })}
				<span
					class="project-count"
					class:zero={counts.active === 0}
					role="button"
					tabindex="-1"
					aria-expanded={open}
					onclick={(event) => {
						event.stopPropagation();
						toggle();
					}}
					onkeydown={(event) => {
						if (event.key !== "Enter" && event.key !== " ") return;
						event.preventDefault();
						event.stopPropagation();
						toggle();
					}}
				>
					{counts.active}
				</span>
			{/snippet}
			{#snippet content()}
				<dl class="project-stats">
					{#each stats as [label, value] (label)}
						<dt>{label}</dt>
						<dd>{value}</dd>
					{/each}
				</dl>
			{/snippet}
		</InfoPopover>
	</span>
</button>

<style>
	.project-item {
		border: 0;
		background: transparent;
		color: var(--ui-fg-secondary);
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
		flex: 1 1 auto;
		min-width: 0;
		width: 100%;
		padding: var(--ui-space-2);
		text-align: left;
		font-size: var(--ui-fs-sm);
		border-radius: var(--ui-r-chip);
	}

	.project-item:hover,
	.project-item.selected {
		color: var(--ui-fg);
	}

	.project-item:hover {
		background: var(--ui-hover);
	}

	.project-item.has-selection {
		color: var(--ui-fg);
		background: var(--app-violet-row);
		box-shadow: inset 2px 0 var(--app-violet);
		border-top-left-radius: 0;
		border-bottom-left-radius: 0;
	}

	.project-item.has-selection .project-mark {
		border-color: var(--app-violet);
	}

	.project-name {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		min-width: 0;
		padding-right: var(--_project-actions-w, 0);
	}

	.project-mark {
		width: 0.875rem;
		height: 0.875rem;
		border-radius: 50%;
		border: 1px solid var(--ui-line-strong);
		flex: none;
		display: grid;
		place-items: center;
	}

	.project-item:hover .project-mark {
		border-color: var(--ui-fg-muted);
	}

	.project-item.selected .project-mark {
		border-color: var(--ui-accent);
	}

	.project-item.selected .project-mark::after {
		content: "";
		width: 0.5rem;
		height: 0.5rem;
		border-radius: 50%;
		background: var(--ui-accent);
	}

	.project-count-wrap {
		margin-left: auto;
		display: inline-flex;
		flex: none;
	}

	.project-count {
		min-width: var(--_project-count-w, 1.75rem);
		color: var(--ui-fg);
		font-size: var(--ui-fs-xs);
		font-variant-numeric: tabular-nums;
		text-align: right;
		cursor: help;
	}

	.project-count.zero {
		color: var(--ui-fg-muted);
		opacity: 0.55;
	}

	.project-stats {
		display: grid;
		grid-template-columns: auto auto;
		gap: 0 var(--ui-space-4);
		margin: 0;
		font-variant-numeric: tabular-nums;
	}

	.project-stats dt {
		color: var(--ui-fg-muted);
	}

	.project-stats dd {
		margin: 0;
		color: var(--ui-fg);
		text-align: right;
	}
</style>
