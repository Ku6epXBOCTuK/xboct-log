<script lang="ts">
	import InfoPopover from "@ku6epxboctuk/ui-kit/components/InfoPopover.svelte";
	import type { EpicProgress } from "#lib/tasks/progress/epic-progress.ts";

	interface Props {
		id: string;
		progress: EpicProgress | null;
		onfilter?: (id: string) => void;
	}

	let { id, progress, onfilter }: Props = $props();

	const empty = $derived(progress === null || progress.total === 0);
	const fill = $derived(
		progress !== null && progress.total > 0
			? Math.round((progress.closed / progress.total) * 100)
			: 0,
	);
	const title = $derived(
		progress !== null && progress.total > 0
			? `${progress.closed}/${progress.total} closed${onfilter ? "; click to show these tasks" : ""}`
			: "No tasks yet",
	);
</script>

<span
	class="epic-marker-wrap"
	data-badge="epic"
	data-state={empty ? "empty" : "filled"}
	data-static={onfilter ? undefined : true}
>
	<InfoPopover
		text={title}
		style={`--_epic-fill: ${fill}%`}
		onclick={() => onfilter?.(id)}
	>
		EPIC
	</InfoPopover>
</span>

<style>
	.epic-marker-wrap {
		display: inline-flex;
		flex: none;
	}
</style>
