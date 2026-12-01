<script lang="ts">
	import type { PlanStatus } from "#lib/api/plans/plans.ts";
	import type { Status } from "#lib/types.ts";

	type StatusDotValue = Status | PlanStatus;
	type StatusDotSize = "sm" | "md" | "lg";

	interface Props {
		status: StatusDotValue;
		size?: StatusDotSize;
	}

	let { status, size = "md" }: Props = $props();
</script>

<span
	class={["status-dot", status]}
	data-status-dot
	data-size={size}
	aria-hidden="true"
></span>

<style>
	.status-dot {
		--dot-size: 0.5625rem;
		width: var(--dot-size);
		height: var(--dot-size);
		border-radius: 50%;
		display: inline-block;
		background: var(--status-open);
		flex: 0 0 auto;
	}

	.status-dot[data-size="sm"] {
		--dot-size: 0.5rem;
	}

	.status-dot[data-size="md"] {
		--dot-size: 0.5625rem;
	}

	.status-dot[data-size="lg"] {
		--dot-size: 0.6875rem;
	}

	.status-dot.backlog {
		background: var(--status-backlog);
	}

	.status-dot.open {
		background: var(--status-open);
	}

	.status-dot.in-progress {
		background: var(--status-in-progress);
	}

	.status-dot.active {
		background: var(--status-active);
	}

	.status-dot.blocked {
		background: var(--status-blocked);
	}

	.status-dot.done {
		background: var(--status-done);
	}

	.status-dot.cancelled {
		background: var(--status-cancelled);
	}
</style>
