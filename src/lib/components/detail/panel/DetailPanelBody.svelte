<script lang="ts">
	import { untrack } from "svelte";
	import { cubicOut } from "svelte/easing";
	import AttachButton from "#lib/components/attachments/AttachButton.svelte";
	import TaskAttachments from "#lib/components/attachments/TaskAttachments.svelte";
	import CommentsOverlay from "#lib/components/detail/comments/CommentsOverlay.svelte";
	import TaskHistory from "#lib/components/detail/history/TaskHistory.svelte";
	import TaskRevisions from "#lib/components/detail/history/TaskRevisions.svelte";
	import DetailActions from "#lib/components/detail/panel/DetailActions.svelte";
	import DetailHeader from "#lib/components/detail/panel/DetailHeader.svelte";
	import PanelOverlay from "#lib/components/detail/panel/PanelOverlay.svelte";
	import TaskEditorFields from "#lib/components/task/TaskEditorFields.svelte";
	import CopyButton from "#lib/components/ui/CopyButton.svelte";
	import DropOverlay from "#lib/components/ui/DropOverlay.svelte";
	import { fileDrop } from "#lib/files/drop.ts";
	import { fieldNavigation } from "#lib/hotkeys/fields.ts";
	import { useBoard } from "#lib/state/board.svelte.ts";
	import type { Task } from "#lib/types.ts";
	import { createDetailPanel } from "./detail-panel.svelte.ts";

	interface Props {
		task: Task;
		onclear: () => void;
		ondelete?: (id: string) => void;
		oncreatechild?: (task: Task) => void;
		onmoved?: (id: string) => void;
	}

	let { task, onclear, ondelete, oncreatechild, onmoved }: Props = $props();

	const board = useBoard();
	const detail = untrack(() =>
		createDetailPanel({
			task: () => task,
			data: board.data,
			tasks: board.tasks,
			projects: board.projects,
			scopes: board.scopes,
			tags: board.tags,
			projectData: board.projectData,
			comments: board.comments,
			stats: board.stats,
			epicProgress: board.epicProgress,
			ui: board.ui,
			bumpAttachments: (id, delta) => board.tasks.bumpAttachments(id, delta),
			onclear,
			ondelete,
			oncreatechild,
			onmoved,
		}),
	);

	function slideRight(node: HTMLElement) {
		const width = node.offsetWidth;

		return {
			duration: 100,
			easing: cubicOut,
			css: (t: number) => `transform: translateX(${(1 - t) * width}px)`,
		};
	}
</script>

<svelte:window onkeydown={detail.onkeydown} />

<aside
	class="detail-panel"
	transition:slideRight
	aria-label="Task details"
	use:fieldNavigation={{ exclude: ".panel-overlay" }}
	use:fileDrop={{
		onfiles: detail.takeFiles,
		ondragchange: (value) => (detail.dragging = value),
	}}
>
	<DetailHeader panel={detail} />
	{#snippet attachmentSection()}
		<TaskAttachments store={detail.attachments} />
	{/snippet}
	{#snippet titleTrailing()}
		<CopyButton text={task.title} label="copy title" />
		<AttachButton
			count={detail.attachments.count}
			fresh={detail.attachments.fresh}
			denied={detail.attachments.denied}
			onpick={detail.attachments.openPicker}
		/>
	{/snippet}
	<div class="panel-body">
		{#key task.id}
			<TaskEditorFields
				editor={detail.editor}
				title={task.title}
				titleId={`task-title-${task.id}`}
				{titleTrailing}
				ontitlecommit={detail.saveTitle}
				ontitlefocus={detail.cancelDraft}
				attachments={attachmentSection}
			/>
		{/key}
		{#if task.plan_names && task.plan_names.length > 0}
			<div class="plan-refs">
				<span class="plan-refs-label">Plans</span>
				{#each task.plan_names as plan (plan.id)}
					<span class="plan-ref">{plan.name}</span>
				{/each}
			</div>
		{/if}
	</div>
	<DetailActions panel={detail} />
	{#if detail.historyOpen}
		<PanelOverlay
			title="History"
			label="Task history"
			onback={detail.closeHistory}
			onclose={detail.close}
		>
			<TaskHistory {task} />
			<div class="previous-versions">
				<div class="previous-versions-heading">Previous versions</div>
				<TaskRevisions {task} />
			</div>
		</PanelOverlay>
	{/if}
	{#if detail.commentsOpen}
		<CommentsOverlay panel={detail} comments={board.comments} />
	{/if}
	{#if detail.dragging}
		<DropOverlay z={30} />
	{/if}
</aside>

<style>
	.detail-panel {
		position: fixed;
		right: 0;
		top: 0;
		bottom: 0;
		z-index: 20;
		width: var(--app-detail-w);
		min-width: 0;
		border-left: 1px solid var(--ui-line);
		background: var(--ui-surface);
		box-shadow: -0.9375rem 0 2.5rem rgb(0 0 0 / 0.28);
		display: flex;
		flex-direction: column;
		overflow: hidden;
	}

	.panel-body {
		padding: var(--ui-space-4) var(--app-edge-pad) var(--ui-space-5);
	}

	.plan-refs {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--ui-space-2);
		margin-top: var(--ui-space-4);
	}

	.plan-refs-label {
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}

	.plan-ref {
		padding: var(--ui-space-1) var(--ui-space-2);
		border: 1px solid var(--ui-line);
		border-radius: var(--ui-r-control);
		color: var(--ui-fg-secondary);
		font-size: var(--ui-fs-xs);
	}

	.previous-versions {
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-2);
		margin-top: var(--ui-space-5);
		padding-top: var(--ui-space-4);
		border-top: 1px solid var(--ui-line);
	}

	.previous-versions-heading {
		font-size: var(--ui-fs-xl);
		font-weight: 600;
		letter-spacing: -0.02em;
	}

	@media (max-width: 820px) {
		.detail-panel {
			width: min(var(--app-detail-w), calc(100vw - var(--app-sidebar-w)));
		}
	}

	@media (max-width: 560px) {
		.detail-panel {
			width: calc(100vw - var(--app-sidebar-w));
		}
	}
</style>
