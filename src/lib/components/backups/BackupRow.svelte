<script lang="ts">
	import type { Snippet } from "svelte";
	import { formatSize } from "#lib/tasks/attachments/attachments.ts";
	import { formatDateTime } from "#lib/tasks/presentation/display.ts";
	import type { BackupItem } from "#lib/types.ts";
	import DatabaseBackup from "~icons/lucide/database-backup";
	import RotateCcw from "~icons/lucide/rotate-ccw";

	interface Props {
		item: BackupItem;
		open?: boolean;
		onselect: () => void;
		children?: Snippet;
	}

	let { item, open = false, onselect, children }: Props = $props();
</script>

<li class="row" class:open>
	<div class="summary">
		<span class="kind-icon"><DatabaseBackup /></span>
		<span class="kind">{item.kind}</span>
		<span class="date">{formatDateTime(item.mtime)}</span>
		<span class="muted">{formatSize(item.size)}</span>
		<span class="name" title={item.path}>{item.name}</span>
		<button type="button" class="restore" onclick={onselect}>
			<RotateCcw />
			Restore
		</button>
	</div>

	{@render children?.()}
</li>

<style>
	.row {
		border: 1px solid var(--ui-line);
		border-radius: var(--ui-r-control);
		background: var(--ui-surface);
	}

	.row.open {
		border-color: var(--ui-line-strong);
	}

	.summary {
		display: flex;
		align-items: center;
		gap: var(--ui-space-3);
		padding: var(--ui-space-2) var(--ui-space-3);
		font-size: var(--ui-fs-sm);
	}

	.kind-icon {
		display: inline-flex;
		flex: none;
		color: var(--ui-fg-muted);
	}

	.kind-icon :global(svg) {
		width: 1rem;
		height: 1rem;
	}

	.kind {
		width: 4.5rem;
		flex: none;
		font-weight: 600;
		color: var(--ui-fg-secondary);
	}

	.date {
		width: 11rem;
		flex: none;
		font-variant-numeric: tabular-nums;
		color: var(--ui-fg-secondary);
	}

	.muted {
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-sm);
		font-variant-numeric: tabular-nums;
	}

	.name {
		flex: 1 1 auto;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		color: var(--ui-fg-muted);
		font-family: var(--ui-font-mono);
		font-size: var(--ui-fs-xs);
	}

	.restore {
		display: inline-flex;
		align-items: center;
		gap: var(--ui-space-2);
		flex: none;
		border: 1px solid var(--ui-line);
		border-radius: var(--ui-r-control);
		background: var(--ui-surface);
		color: var(--ui-fg-secondary);
		padding: var(--ui-space-1) var(--ui-space-3);
		min-height: var(--ui-control-h-sm);
		font: inherit;
		font-weight: 500;
		cursor: pointer;
	}

	.restore:hover {
		color: var(--ui-fg);
		background: var(--ui-hover);
	}

	.restore :global(svg) {
		width: 0.875rem;
		height: 0.875rem;
	}
</style>
