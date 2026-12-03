<script lang="ts">
	import Badge from "@ku6epxboctuk/ui-kit/components/Badge.svelte";
	import Chip from "@ku6epxboctuk/ui-kit/components/Chip.svelte";
	import InfoPopover from "@ku6epxboctuk/ui-kit/components/InfoPopover.svelte";
	import type { Snippet } from "svelte";
	import BlockedBadge from "#lib/components/table/BlockedBadge.svelte";
	import BlockingBadge from "#lib/components/table/BlockingBadge.svelte";
	import EpicBadge from "#lib/components/table/EpicBadge.svelte";
	import CopyButton from "#lib/components/ui/CopyButton.svelte";
	import StatusDot from "#lib/components/ui/StatusDot.svelte";
	import {
		formatDate,
		localToday,
		STATUS_LABELS,
	} from "#lib/tasks/presentation/display.ts";
	import type { EpicProgress } from "#lib/tasks/progress/epic-progress.ts";
	import { CLOSED_STATUSES, type Scope, type Task } from "#lib/types.ts";
	import Paperclip from "~icons/lucide/paperclip";

	interface Props {
		task: Task;
		scoped: boolean;
		scope: Scope | null;
		projectName: string;
		showProject: boolean;
		isselected: boolean;
		progress: EpicProgress | null;
		blockers: string[];
		blocking: string[];
		onselect?: () => void;
		onepic?: (id: string) => void;
		action?: Snippet<[Task]>;
	}

	let {
		task,
		scoped,
		scope,
		projectName,
		showProject,
		isselected,
		progress,
		blockers,
		blocking,
		onselect,
		onepic,
		action,
	}: Props = $props();

	const today = localToday();
	const epicId = $derived(task.epic_id ?? null);

	const overdue = $derived(
		task.due_at !== null &&
			task.due_at !== undefined &&
			task.due_at < today &&
			!CLOSED_STATUSES.includes(task.status),
	);

	function filterEpic(epicId: string | null) {
		if (epicId !== null) {
			onepic?.(epicId);
		}
	}
</script>

<tr
	onclick={onselect}
	class:interactive={onselect !== undefined}
	class={isselected ? "row-selected" : ""}
	data-task-id={task.id}
	aria-current={isselected ? "true" : undefined}
>
	<td class="task-id" data-cell="task-id">
		<div class="task-id-inner">
			<span class="task-id-text">{task.id}</span>
			<CopyButton
				text={task.id}
				label="Copy task id"
				size="sm"
				onclick={(event) => event.stopPropagation()}
			/>
		</div>
	</td>
	{#if showProject}
		<td class="project-label optional-column">{projectName}</td>
	{/if}
	<td class="scope-cell optional-column">
		{#if scope !== null}
			<Badge variant="outline" size="xs">{scope.name}</Badge>
		{:else if scoped}
			<Badge variant="dashed" size="xs">no scope</Badge>
		{/if}
	</td>
	<td class="task-title">
		<div class="title-row">
			<span class="task-title-text" title={task.title}>{task.title}</span>
			{#if task.is_epic}
				<EpicBadge
					id={task.id}
					{progress}
					onfilter={(target) => onepic?.(target)}
				/>
			{:else if epicId !== null}
				<span class="epic-filter-slot" data-badge="epic-filter">
					<InfoPopover
						text="Show tasks of this epic"
						onclick={() => filterEpic(epicId)}
					>
						{epicId}
					</InfoPopover>
				</span>
			{/if}
			{#if task.status === "blocked"}
				<BlockedBadge {blockers} reason={task.blocked_reason ?? null} />
			{/if}
			<BlockingBadge blocked={blocking} />
		</div>
	</td>
	<td class="attach-cell optional-column">
		{#if (task.attachments_count ?? 0) > 0}
			<InfoPopover text="Attached files" class="attach-icon">
				{#snippet icon()}
					<Paperclip />
				{/snippet}
				{task.attachments_count ?? 0}
			</InfoPopover>
		{/if}
	</td>
	<td
		class="tags-cell optional-column"
		title={task.tags.map((tag) => `#${tag}`).join(" ")}
	>
		<div class="tag-list">
			{#each task.tags as tag (tag)}
				<Chip>#{tag}</Chip>
			{/each}
		</div>
	</td>
	<td>
		<span class="status-label">
			<StatusDot status={task.status} />
			{STATUS_LABELS[task.status]}
		</span>
	</td>
	<td class={`priority-label ${task.priority} optional-column`}>
		{task.priority}
	</td>
	<td class="estimate-label optional-column">
		{task.estimate ?? ""}
	</td>
	<td class="date-label optional-column">
		{formatDate(task.created_at)}
	</td>
	<td class={`due-label optional-column ${overdue ? "due-overdue" : ""}`}>
		{task.due_at ? formatDate(task.due_at) : ""}
	</td>
	<td class="date-label optional-column">
		{task.closed_at ? formatDate(task.closed_at) : ""}
	</td>
	{#if action}
		<td class="action-cell">
			{@render action(task)}
		</td>
	{/if}
</tr>

<style>
	td {
		padding: var(--ui-space-3);
		border-bottom: 1px solid var(--ui-line);
		color: var(--ui-fg-secondary);
		font-size: var(--ui-fs-md);
		vertical-align: middle;
	}

	tr.interactive {
		cursor: pointer;
	}

	tr:not(.row-selected):hover td {
		background: var(--ui-hover);
	}

	.row-selected td {
		background: var(--app-violet-row);
	}

	.row-selected td:first-child {
		box-shadow: inset 3px 0 var(--app-violet);
	}

	.row-selected .task-id {
		color: var(--app-violet-ink);
		font-weight: 600;
	}

	.row-selected:hover td {
		background: color-mix(
			in oklch,
			var(--app-violet-row) 88%,
			var(--app-violet)
		);
	}

	.task-id {
		padding-left: var(--ui-space-5);
		color: var(--ui-fg-muted);
		font-family: var(--ui-font-mono);
		font-size: var(--ui-fs-xs);
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
		overflow: hidden;
	}

	.task-id-inner {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--ui-space-2);
		min-width: 0;
	}

	.task-id-text {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		direction: rtl;
		text-align: left;
	}

	.task-title {
		color: var(--ui-fg);
		overflow: hidden;
	}

	.title-row {
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
		overflow: hidden;
	}

	.task-title-text {
		flex: 1 1 auto;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.epic-filter-slot {
		display: contents;
	}

	.scope-cell {
		overflow: hidden;
	}

	.tags-cell {
		overflow: hidden;
	}

	.attach-cell {
		text-align: center;
	}

	.tag-list {
		display: flex;
		gap: var(--ui-space-1);
		flex-wrap: wrap;
		row-gap: var(--ui-space-1);
		overflow: hidden;
	}

	.status-label {
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
		color: var(--ui-fg-secondary);
		white-space: nowrap;
		overflow: hidden;
	}

	.priority-label {
		text-transform: lowercase;
		color: var(--ui-fg-secondary);
		white-space: nowrap;
		overflow: hidden;
	}

	.priority-label.critical {
		color: var(--app-priority-critical);
		font-weight: 600;
	}

	.priority-label.high {
		color: var(--app-priority-high);
		font-weight: 600;
	}

	.date-label {
		color: var(--ui-fg-muted);
		white-space: nowrap;
		overflow: hidden;
		font-variant-numeric: tabular-nums;
	}

	.estimate-label {
		color: var(--ui-fg-muted);
		font-family: var(--ui-font-mono);
		font-size: var(--ui-fs-xs);
	}

	.action-cell {
		text-align: right;
		white-space: nowrap;
	}

	.project-label {
		color: var(--ui-fg-secondary);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.due-overdue {
		color: var(--app-priority-critical);
		font-weight: 600;
	}

	@media (max-width: 1100px) {
		td {
			padding-inline: var(--ui-space-2);
		}

		.task-id {
			padding-left: var(--ui-space-4);
		}
	}
</style>
