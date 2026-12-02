<script lang="ts">
	import type { PlanStatus } from "#lib/api/plans/plans.ts";

	interface Props {
		status: PlanStatus;
	}

	let { status }: Props = $props();
</script>

<span class="status-dot {status}" aria-hidden="true"></span>

<style>
	.status-dot {
		display: inline-block;
		flex: none;
		width: 0.5rem;
		height: 0.5rem;
		border-radius: 50%;
		background: var(--app-status-backlog);
	}

	.status-dot.active {
		background: var(--app-status-active);
	}

	.status-dot.done {
		background: var(--app-status-done);
	}

	.status-dot.cancelled {
		background: var(--app-status-cancelled);
	}
</style>
