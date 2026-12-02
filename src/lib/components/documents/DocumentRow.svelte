<script lang="ts">
	import type { Document } from "#lib/api/plans/documents.ts";

	interface Props {
		document: Document;
		active: boolean;
		onselect: () => void;
	}

	let { document, active, onselect }: Props = $props();
</script>

<button class="document-link" class:active onclick={onselect}>
	<span class="document-key">{document.key}</span>
	<span class="document-title">{document.title}</span>
	<span class="document-meta">
		{document.kind}
		· {document.status}{document.deleted_at === null ? "" : " · deleted"}
	</span>
</button>

<style>
	.document-link {
		width: 100%;
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-1);
		padding: var(--ui-space-2) var(--ui-space-3);
		border: 0;
		border-radius: var(--ui-r-control);
		background: transparent;
		color: var(--ui-fg-secondary);
		text-align: left;
		cursor: pointer;
	}

	.document-link:hover {
		background: var(--ui-hover);
	}

	.document-link.active {
		background: var(--ui-selected);
		color: var(--ui-fg);
	}

	.document-key {
		font-family: var(--ui-font-mono);
		font-size: var(--ui-fs-sm);
	}

	.document-title {
		font-size: var(--ui-fs-md);
	}

	.document-meta {
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
	}
</style>
