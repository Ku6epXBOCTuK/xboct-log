<script lang="ts">
	import { createBackup } from "#lib/api/workspace/backups.ts";
	import { messageOf } from "#lib/tasks/presentation/display.ts";
	import CircleCheck from "~icons/lucide/circle-check";
	import CircleX from "~icons/lucide/circle-x";
	import DatabaseBackup from "~icons/lucide/database-backup";
	import LoaderCircle from "~icons/lucide/loader-circle";

	type Phase = "idle" | "busy" | "done" | "error";

	const RESET_MS = 10_000;

	let phase = $state<Phase>("idle");
	let detail = $state("");
	let timer: ReturnType<typeof setTimeout> | undefined;

	const status = $derived(
		phase === "done"
			? "Backup done"
			: phase === "error"
				? "Backup failed"
				: phase === "busy"
					? "Backing up..."
					: "",
	);

	function settle(next: "done" | "error", message: string) {
		phase = next;
		detail = message;
		clearTimeout(timer);
		timer = setTimeout(() => {
			phase = "idle";
			detail = "";
		}, RESET_MS);
	}

	async function run() {
		if (phase !== "idle") return;
		phase = "busy";
		detail = "";
		try {
			const result = await createBackup({});
			settle("done", result.path);
		} catch (error) {
			settle("error", messageOf(error));
		}
	}
</script>

<div class="backup-control">
	<p
		class="backup-status"
		class:done={phase === "done"}
		class:error={phase === "error"}
		title={detail}
	>
		{status}
	</p>
	<button
		class="backup-button"
		class:done={phase === "done"}
		class:error={phase === "error"}
		type="button"
		onclick={run}
		disabled={phase !== "idle"}
		title={detail || status || "Back up now"}
	>
		{#if phase === "busy"}
			<span class="spin"><LoaderCircle /></span>
		{:else if phase === "done"}
			<CircleCheck />
		{:else if phase === "error"}
			<CircleX />
		{:else}
			<DatabaseBackup />
		{/if}
		<span class="backup-label">Back up now</span>
	</button>
</div>

<style>
	.backup-control {
		margin-top: auto;
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-2);
	}

	.backup-status {
		margin: 0;
		height: 1rem;
		line-height: 1rem;
		font-size: var(--ui-fs-xs);
		font-weight: 600;
		color: var(--ui-fg-muted);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.backup-status.done {
		color: var(--app-green-ink);
	}

	.backup-status.error {
		color: var(--ui-accent-ink);
	}

	.backup-button {
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
		width: 100%;
		border: 1px solid var(--ui-line);
		border-radius: var(--ui-r-control);
		background: var(--ui-surface);
		color: var(--ui-fg-secondary);
		padding: var(--ui-space-2) var(--ui-space-3);
		min-height: var(--ui-control-h-md);
		font-size: var(--ui-fs-sm);
		font-weight: 500;
	}

	.backup-button:hover:not(:disabled) {
		color: var(--ui-fg);
		background: var(--ui-hover);
	}

	.backup-button:disabled {
		cursor: not-allowed;
	}

	.backup-button:disabled:not(.done):not(.error) {
		opacity: 0.6;
		cursor: progress;
	}

	.backup-button.done {
		border-color: var(--app-green);
		background: var(--app-green-surface);
		color: var(--app-green-ink);
	}

	.backup-button.error {
		border-color: var(--ui-accent);
		background: var(--ui-danger-surface);
		color: var(--ui-accent-ink);
	}

	.backup-button.done:disabled,
	.backup-button.error:disabled {
		opacity: 1;
	}

	.backup-button :global(svg) {
		width: 1rem;
		height: 1rem;
		flex: none;
	}

	.spin {
		display: inline-flex;
		animation: spin 0.9s linear infinite;
	}

	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
</style>
