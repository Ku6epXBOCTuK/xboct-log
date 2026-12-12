<script lang="ts">
	import IconButton from "@ku6epxboctuk/ui-kit/components/IconButton.svelte";
	import EpicBadge from "#lib/components/table/EpicBadge.svelte";
	import CopyButton from "#lib/components/ui/CopyButton.svelte";
	import ErrorNote from "#lib/components/ui/ErrorNote.svelte";
	import StatusDot from "#lib/components/ui/StatusDot.svelte";
	import type { TaskPanel } from "#lib/state/tasks/task-panel.ts";
	import {
		CLOSED_REASON_LABELS,
		formatDateTime,
		isClosedReason,
		STATUS_LABELS,
	} from "#lib/tasks/presentation/display.ts";
	import type { Task } from "#lib/types.ts";
	import Clock3 from "~icons/lucide/clock-3";
	import MessageSquare from "~icons/lucide/message-square";
	import X from "~icons/lucide/x";

	interface Props {
		panel: TaskPanel;
	}

	let { panel }: Props = $props();
	const task = $derived(panel.task);

	function stamp(value: Task): string {
		return value.closed_at != null
			? formatDateTime(value.closed_at)
			: formatDateTime(value.updated_at);
	}
</script>

<div class="detail-head">
	<div class="detail-top">
		<div class="detail-id">
			<span class="detail-id-badge">
				<span class="epic-badge">{task.id}</span>
				<CopyButton
					size="sm"
					text={task.id}
					label="Copy task id"
					title="Copy task id"
				/>
			</span>
			{#if task.is_epic}
				<EpicBadge id={task.id} progress={panel.epicProgress} />
			{/if}
			<StatusDot status={task.status} />
			<span>{STATUS_LABELS[task.status]}</span>
			{#if isClosedReason(task.closed_reason)}
				<span class="muted">{CLOSED_REASON_LABELS[task.closed_reason]}</span>
			{/if}
			<span class="muted">{panel.saving ? "saving…" : stamp(task)}</span>
		</div>
		<div class="detail-actions">
			<IconButton
				label="Task history"
				title="Task history"
				onclick={panel.openHistory}
			>
				<Clock3 />
			</IconButton>
			<IconButton
				label="Task comments"
				title="Task comments"
				onclick={panel.openComments}
			>
				<MessageSquare />
			</IconButton>
			<IconButton label="Close task details" onclick={panel.close}>
				<X />
			</IconButton>
		</div>
	</div>
	<ErrorNote message={panel.failure} />
</div>

<style>
	.detail-head {
		flex: none;
		padding: var(--app-edge-pad) var(--app-edge-pad) 0;
	}

	.detail-top {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: var(--ui-space-2);
	}

	.detail-id {
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
		min-width: 0;
	}

	.detail-id-badge {
		display: inline-flex;
		align-items: center;
		gap: var(--ui-space-1);
		flex: none;
		margin-right: var(--ui-space-2);
	}

	.detail-id-badge :global(.epic-badge) {
		margin-left: 0;
	}

	.detail-actions {
		display: flex;
		align-items: center;
		gap: var(--ui-space-1);
		flex: none;
	}

	.muted {
		color: var(--ui-fg-muted);
		font-variant-numeric: tabular-nums;
	}
</style>
