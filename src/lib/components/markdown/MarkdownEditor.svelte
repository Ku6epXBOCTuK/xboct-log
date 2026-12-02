<script lang="ts">
	import TextArea from "@ku6epxboctuk/ui-kit/components/TextArea.svelte";
	import { type Snippet, untrack } from "svelte";
	import MarkdownView from "#lib/components/markdown/MarkdownView.svelte";
	import { appendMarkdown, markdownDrop } from "#lib/files/markdown-drop.ts";
	import { matchesHotkey } from "#lib/hotkeys/hotkeys.ts";
	import { indentSelection } from "#lib/markdown/editing.ts";
	import Eye from "~icons/lucide/eye";
	import EyeOff from "~icons/lucide/eye-off";
	import WrapText from "~icons/lucide/wrap-text";

	interface Props {
		value: string;
		label: string;
		placeholder?: string;
		repo?: string | null;
		target?: string;
		height?: string;
		resizable?: boolean;
		rows?: number;
		actions?: Snippet;
		oninput?: (value: string) => void;
		oninsert?: (value: string) => void;
		onfocus?: () => void;
		onblur?: () => void;
	}

	let {
		value = $bindable(""),
		label,
		placeholder = "",
		repo = null,
		target,
		height = "10rem",
		resizable = false,
		rows = 3,
		actions,
		oninput,
		oninsert,
		onfocus,
		onblur,
	}: Props = $props();

	type EditorMode = "edit" | "preview";

	function initialMode(text: string): EditorMode {
		return text.trim() === "" ? "edit" : "preview";
	}

	let area: HTMLTextAreaElement | undefined = $state();
	let mode = $state<EditorMode>(initialMode(value));
	let previewText = $state(value);
	let wrap = $state(true);
	let shownTarget: string | undefined;

	$effect(() => {
		if (target === undefined || target === shownTarget) return;
		shownTarget = target;
		untrack(() => {
			mode = initialMode(value);
			previewText = value;
		});
	});

	function change(event: Event) {
		value = (event.currentTarget as HTMLTextAreaElement).value;
		oninput?.(value);
	}

	function takeMarkdown(markdown: string) {
		const next = appendMarkdown(value, markdown);
		if (next === value) return;
		value = next;
		mode = "edit";
		oninsert?.(next);
	}

	function togglePreview() {
		if (mode === "preview") {
			mode = "edit";
			return;
		}
		previewText = value;
		mode = "preview";
	}

	function toggleWrap() {
		wrap = !wrap;
	}

	function handleKeydown(event: KeyboardEvent) {
		if (matchesHotkey(event, "alt+z")) {
			event.preventDefault();
			toggleWrap();
			return;
		}
		if (event.key !== "Tab" || event.ctrlKey || event.altKey || event.metaKey) {
			return;
		}

		const element = area;
		if (element === undefined) return;
		event.preventDefault();

		const edit = indentSelection(
			element.value,
			element.selectionStart,
			element.selectionEnd,
			event.shiftKey,
		);
		if (edit === null) return;

		value = edit.value;
		element.value = edit.value;
		element.setSelectionRange(edit.start, edit.end);
		oninput?.(edit.value);
	}
</script>

<div class="md-editor">
	<div
		class="md-box"
		style:height
		style:resize={resizable ? "vertical" : undefined}
		use:markdownDrop={{ ontext: takeMarkdown }}
	>
		{#if mode === "preview"}
			<div class="md-preview">
				{#if previewText.trim() === ""}
					<p class="md-empty">Nothing to preview</p>
				{:else}
					<MarkdownView text={previewText} {repo} />
				{/if}
			</div>
		{:else}
			<TextArea
				class="md-input"
				bind:element={area}
				{value}
				{rows}
				wrap={wrap ? "soft" : "off"}
				style="white-space: {wrap ? "pre-wrap" : "pre"}; overflow-wrap: {wrap
					? "anywhere"
					: "normal"}"
				oninput={change}
				onfocus={() => onfocus?.()}
				onblur={() => onblur?.()}
				onkeydown={handleKeydown}
				{placeholder}
				aria-label={label}
			/>
		{/if}
	</div>
	<div class="md-actions">
		<button
			class="md-toggle"
			type="button"
			onclick={togglePreview}
			aria-pressed={mode === "preview"}
		>
			{#if mode === "preview"}
				<EyeOff />
				Edit
			{:else}
				<Eye />
				Preview
			{/if}
		</button>
		{#if mode !== "preview"}
			<button
				class="md-toggle"
				type="button"
				onclick={toggleWrap}
				aria-pressed={wrap}
				aria-label="Wrap long lines"
				title="Wrap long lines (Alt+Z)"
			>
				<WrapText />
				Wrap
			</button>
		{/if}
		{@render actions?.()}
	</div>
</div>

<style>
	.md-editor {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	.md-box {
		min-height: 6rem;
		overflow: hidden;
	}

	.md-box :global(textarea) {
		height: 100%;
		min-height: 0;
		resize: none;
		font-family: var(--ui-font-mono);
		font-size: var(--ui-fs-sm);
	}

	.md-preview {
		height: 100%;
		border: 1px solid var(--ui-line-strong);
		border-radius: var(--ui-r-control);
		background: var(--ui-field);
		padding: var(--ui-space-3);
		overflow: auto;
	}

	.md-empty {
		margin: 0;
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-sm);
	}

	.md-actions {
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
		margin-top: var(--ui-space-2);
	}

	.md-toggle {
		display: inline-flex;
		align-items: center;
		gap: var(--ui-space-1);
		border: 1px solid var(--ui-line);
		border-radius: var(--ui-r-chip);
		padding: 0 var(--ui-space-2);
		min-height: 1.5rem;
		font-size: var(--ui-fs-xs);
		color: var(--ui-fg-muted);
	}

	.md-toggle:hover {
		border-color: var(--ui-line-strong);
		color: var(--ui-fg);
	}

	.md-toggle[aria-pressed="true"] {
		background: var(--ui-selected);
		color: var(--ui-fg);
	}

	.md-toggle :global(svg) {
		width: 0.9rem;
		height: 0.9rem;
	}
</style>
