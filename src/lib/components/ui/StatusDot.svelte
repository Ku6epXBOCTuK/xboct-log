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
		--_dot-size: 0.5625rem;
		width: var(--_dot-size);
		height: var(--_dot-size);
		border-radius: 50%;
		display: inline-block;
		background: var(--app-status-open);
		flex: 0 0 auto;
	}

	.status-dot[data-size="sm"] {
		--_dot-size: 0.5rem;
	}

	.status-dot[data-size="md"] {
		--_dot-size: 0.5625rem;
	}

	.status-dot[data-size="lg"] {
		--_dot-size: 0.6875rem;
	}

	.status-dot.backlog {
		background: var(--app-status-backlog);
	}

	.status-dot.open {
		background: var(--app-status-open);
	}

	.status-dot.in-progress {
		background: var(--app-status-in-progress);
	}

	.status-dot.active {
		background: var(--app-status-active);
	}

	.status-dot.blocked {
		background: var(--app-status-blocked);
	}

	.status-dot.done {
		background: var(--app-status-done);
	}

	.status-dot.cancelled {
		background: var(--app-status-cancelled);
	}
</style>
