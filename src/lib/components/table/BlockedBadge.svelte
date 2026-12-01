<script lang="ts">
	import InfoPopover from "@ku6epxboctuk/ui-kit/components/InfoPopover.svelte";
	import Ban from "~icons/lucide/ban";
	import Clock from "~icons/lucide/clock";
	import TriangleAlert from "~icons/lucide/triangle-alert";

	interface Props {
		blockers: string[];
		reason: string | null;
	}

	let { blockers, reason }: Props = $props();

	const waitingFor = $derived(reason ?? "");
	const externalBlock = $derived(blockers.length === 0 && waitingFor !== "");
	const blockedText = $derived(`Blocked by ${blockers.join(", ")}`);
	const waitingText = $derived(`Waiting for: ${waitingFor}`);
</script>

<span class="blocked-badge" data-badge="blocked">
	{#if blockers.length > 0}
		<InfoPopover text={blockedText}>
			{#snippet icon()}
				<Ban />
			{/snippet}
			{blockers.length}
		</InfoPopover>
	{:else if externalBlock}
		<InfoPopover text={waitingText}>
			{#snippet icon()}
				<Clock />
			{/snippet}
		</InfoPopover>
	{:else}
		<span data-state="empty" class="blocked-empty-slot">
			<InfoPopover text="Blocked, no reason given">
				{#snippet icon()}
					<TriangleAlert />
				{/snippet}
			</InfoPopover>
		</span>
	{/if}
</span>

<style>
	.blocked-badge {
		display: inline-flex;
		flex: none;
	}

	.blocked-empty-slot {
		display: contents;
	}
</style>
