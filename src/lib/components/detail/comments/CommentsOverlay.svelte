<script lang="ts">
	import IconButton from "@ku6epxboctuk/ui-kit/components/IconButton.svelte";
	import TaskComments from "#lib/components/detail/comments/TaskComments.svelte";
	import PanelOverlay from "#lib/components/detail/panel/PanelOverlay.svelte";
	import MarkdownView from "#lib/components/markdown/MarkdownView.svelte";
	import StatusDot from "#lib/components/ui/StatusDot.svelte";
	import type { CommentsStore } from "#lib/state/tasks/comments.svelte.ts";
	import type { TaskPanel } from "#lib/state/tasks/task-panel.ts";
	import { STATUS_LABELS } from "#lib/tasks/presentation/display.ts";
	import RefreshCw from "~icons/lucide/refresh-cw";

	interface Props {
		panel: TaskPanel;
		comments: CommentsStore;
	}

	let { panel, comments }: Props = $props();
	const task = $derived(panel.task);
</script>

<PanelOverlay
	title="Comments"
	label="Task comments"
	onback={panel.closeComments}
	onclose={panel.close}
>
	{#snippet actions()}
		<IconButton
			label="Reload comments"
			title="Reload comments"
			onclick={panel.reloadComments}
		>
			<RefreshCw />
		</IconButton>
	{/snippet}
	<div class="task-summary">
		<div class="summary-title">{task.title}</div>
		<div class="summary-meta">
			<span class="epic-badge">{task.id}</span>
			<StatusDot status={task.status} />
			<span>{STATUS_LABELS[task.status]}</span>
		</div>
		{#if (task.description ?? "").trim() !== ""}
			<div class="summary-description">
				<MarkdownView text={task.description ?? ""} repo={panel.repo} />
			</div>
		{/if}
	</div>
	<TaskComments taskId={task.id} {comments} repo={panel.repo} />
</PanelOverlay>

<style>
	.task-summary {
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-2);
		padding-bottom: var(--ui-space-4);
		border-bottom: 1px solid var(--ui-line);
	}

	.summary-title {
		font-size: var(--ui-fs-lg);
		font-weight: 600;
		line-height: 1.3;
	}

	.summary-meta {
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-sm);
	}

	.summary-description {
		margin: 0;
	}
</style>
