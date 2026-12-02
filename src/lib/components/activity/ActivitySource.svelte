<script lang="ts">
	interface Props {
		source: string;
		client: string | null | undefined;
	}

	let { source, client }: Props = $props();
</script>

<span class="source" data-source={source}>{source}</span>
{#if client != null}
	<span class="client">{client}</span>
{/if}

<style>
	.source {
		border: 1px solid var(--ui-line);
		border-radius: var(--ui-r-chip);
		padding: 0 var(--ui-space-2);
		font-size: var(--ui-fs-xs);
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		white-space: nowrap;
	}

	.source[data-source="mcp"] {
		border-color: var(--ui-accent);
		color: var(--ui-accent-ink);
	}

	.source[data-source="ui"] {
		color: var(--ui-fg-muted);
	}

	.client {
		display: block;
		margin-top: var(--ui-space-1);
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
	}
</style>
