<script lang="ts">
	import InfoPopover from "@ku6epxboctuk/ui-kit/components/InfoPopover.svelte";
	import IconButton from "@ku6epxboctuk/ui-kit/components/IconButton.svelte";
	import CircleHelp from "~icons/lucide/circle-help";
</script>

<span class="search-help" data-panel="search-help">
	<InfoPopover label="Search syntax" hover={false}>
		{#snippet trigger({ open, toggle })}
			<IconButton
				label="Search syntax"
				size="sm"
				expanded={open}
				onclick={toggle}
			>
				<CircleHelp />
			</IconButton>
		{/snippet}
		{#snippet content()}
			<dl>
				<dt><code>=29</code></dt>
				<dd>exact task number, shown even when filters hide it</dd>
				<dt><code>=LOG-29</code></dt>
				<dd>exact task id</dd>
				<dt><code>129 130</code></dt>
				<dd>several queries at once, any match counts</dd>
				<dt><code>"add button"</code></dt>
				<dd>an exact phrase</dd>
				<dt><code>crash</code></dt>
				<dd>part of a title, description, id or epic</dd>
			</dl>
		{/snippet}
	</InfoPopover>
</span>

<style>
	.search-help {
		display: inline-flex;
	}

	dl {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: var(--ui-space-2) var(--ui-space-3);
		margin: 0;
	}

	dt {
		color: var(--ui-fg);
		white-space: nowrap;
	}

	dd {
		margin: 0;
	}

	code {
		font-family: var(--ui-font-mono);
		font-size: var(--ui-fs-xs);
	}
</style>
