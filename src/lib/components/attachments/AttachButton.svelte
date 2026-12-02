<script lang="ts">
	import IconButton from "@ku6epxboctuk/ui-kit/components/IconButton.svelte";
	import Paperclip from "~icons/lucide/paperclip";
	import Upload from "~icons/lucide/upload";
	import Ban from "~icons/lucide/ban";

	interface Props {
		count: number;
		fresh?: boolean;
		busy?: boolean;
		denied?: boolean;
		onpick: () => void;
		icon?: "paperclip" | "upload";
		size?: "sm" | "md" | "lg";
	}

	let {
		count,
		fresh = false,
		busy = false,
		denied = false,
		onpick,
		icon = "paperclip",
		size = "md",
	}: Props = $props();

	const label = $derived(
		denied
			? "That file type is not supported"
			: count === 0
				? "Attach a file"
				: `Attach a file, ${count} attached`,
	);
</script>

<span
	class="attach-button"
	data-state={fresh && !denied ? "fresh" : denied ? "denied" : undefined}
	class:is-denied={denied}
>
	<IconButton
		{label}
		title={label}
		{size}
		data-role="attach"
		disabled={busy}
		onclick={onpick}
	>
		{#if denied}
			<Ban />
		{:else if icon === "upload"}
			<Upload />
		{:else}
			<Paperclip />
		{/if}
	</IconButton>
	{#if count > 0}
		<span class="attach-badge" class:is-fresh={fresh}>{count}</span>
	{/if}
</span>

<style>
	.attach-button {
		position: relative;
		display: inline-flex;
		flex: none;
	}

	.attach-button.is-denied {
		animation: attach-deny 550ms ease-in-out 2;
	}

	@keyframes attach-deny {
		0%,
		100% {
			transform: scale(1);
		}

		45% {
			transform: scale(1.22);
		}
	}

	.attach-badge {
		position: absolute;
		top: -0.2rem;
		right: -0.2rem;
		display: grid;
		place-items: center;
		min-width: 1rem;
		height: 1rem;
		padding: 0 0.2rem;
		border-radius: 999px;
		background: var(--ui-accent);
		color: var(--ui-on-accent);
		font-size: 0.625rem;
		font-weight: 700;
		line-height: 1;
		pointer-events: none;
	}

	.attach-badge.is-fresh {
		animation: attach-pop 700ms ease-out;
	}

	@keyframes attach-pop {
		0% {
			transform: scale(0.6);
			box-shadow: 0 0 0 0 color-mix(in oklch, var(--ui-accent) 55%, transparent);
		}

		45% {
			transform: scale(1.3);
		}

		100% {
			transform: scale(1);
			box-shadow: 0 0 0 0.4rem transparent;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.attach-badge.is-fresh {
			animation: none;
		}

		.attach-button.is-denied {
			animation: none;
		}
	}
</style>
