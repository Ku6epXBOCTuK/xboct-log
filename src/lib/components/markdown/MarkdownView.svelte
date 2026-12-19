<script lang="ts">
	import type { Attachment } from "svelte/attachments";
	import ImageViewer from "#lib/components/ui/ImageViewer.svelte";
	import { openExternal, openRepoFile } from "#lib/host/embed.ts";
	import { canonicalPageUrl, displayUrl } from "#lib/host/server-url.ts";
	import { classifyLink, repoPath } from "#lib/markdown/links.ts";
	import { renderMarkdown } from "#lib/markdown/render.ts";
	import { appHref } from "#lib/navigation/href.ts";
	import { gotoStable, stableHref } from "#lib/navigation/stable-uri.ts";
	import { useBoard } from "#lib/state/board.svelte.ts";
	import { goto } from "$app/navigation";
	import { page } from "$app/state";

	interface Props {
		text: string;
		class?: string;
		repo?: string | null;
	}

	let { text, class: className = "", repo = null }: Props = $props();

	const board = useBoard();

	let html = $derived(renderMarkdown(text));
	let viewing = $state<{ src: string; openUrl: string; alt: string }>();

	function pageUrl(): URL {
		return canonicalPageUrl(board.origin, page.url.pathname, page.url.search);
	}

	function onClick(event: MouseEvent) {
		const target = event.target;
		if (!(target instanceof Element)) return;

		const anchor = target.closest("a");
		if (anchor !== null) {
			const href = anchor.getAttribute("href") ?? "";
			const stable = stableHref(href);
			if (stable !== null) {
				event.preventDefault();
				void gotoStable(href);
				return;
			}

			const base = pageUrl();
			const kind = classifyLink(href, base.href);
			if (kind === "ignore") return;

			const url = new URL(href, base);
			if (kind === "task" || kind === "app") {
				event.preventDefault();
				void goto(appHref(url));
				return;
			}

			event.preventDefault();
			if (kind === "media") {
				view(
					displayUrl(board.origin, url),
					url.href,
					anchor.getAttribute("title") ?? "",
				);
				return;
			}

			if (kind === "file") {
				const path = repoPath(href);
				if (path !== null) openRepoFile(repo ?? "", path, url.href);
				return;
			}

			openExternal(url.href);
			return;
		}

		const image = target.closest("img");
		if (image === null) return;

		event.preventDefault();
		const raw = image.getAttribute("src") ?? image.src;
		const url = new URL(raw, pageUrl());
		view(displayUrl(board.origin, url), url.href, image.alt);
	}

	function view(src: string, openUrl: string, alt: string) {
		viewing = { src, openUrl, alt };
	}

	const follow: Attachment<HTMLElement> = (node) => {
		node.addEventListener("click", onClick);
		return () => node.removeEventListener("click", onClick);
	};
</script>

{#if html !== ""}
	<div class="markdown-body {className}" {@attach follow}>
		<!-- eslint-disable-next-line svelte/no-at-html-tags -- renderMarkdown escapes raw html and rejects unsafe links -->
		{@html html}
	</div>
{/if}

{#if viewing !== undefined}
	<ImageViewer
		src={viewing.src}
		openUrl={viewing.openUrl}
		alt={viewing.alt}
		title={viewing.alt || "Image"}
		onclose={() => (viewing = undefined)}
	/>
{/if}

<style>
	.markdown-body {
		font-size: var(--ui-fs-sm);
		line-height: 1.55;
		color: var(--ui-fg-secondary);
		overflow-wrap: anywhere;
	}

	.markdown-body > :global(:first-child) {
		margin-top: 0;
	}

	.markdown-body > :global(:last-child) {
		margin-bottom: 0;
	}

	.markdown-body :global(p) {
		margin: 0 0 var(--ui-space-3);
	}

	.markdown-body :global(h1),
	.markdown-body :global(h2),
	.markdown-body :global(h3),
	.markdown-body :global(h4) {
		margin: var(--ui-space-4) 0 var(--ui-space-2);
		color: var(--ui-fg);
		font-weight: 600;
		line-height: 1.25;
	}

	.markdown-body :global(h1) {
		font-size: var(--ui-fs-xl);
	}

	.markdown-body :global(h2) {
		font-size: var(--ui-fs-lg);
	}

	.markdown-body :global(h3),
	.markdown-body :global(h4) {
		font-size: var(--ui-fs-md);
	}

	.markdown-body :global(ul),
	.markdown-body :global(ol) {
		margin: 0 0 var(--ui-space-3);
		padding-left: var(--ui-space-5);
	}

	.markdown-body :global(li) {
		margin: 0 0 var(--ui-space-1);
	}

	.markdown-body :global(li > p) {
		margin: 0;
	}

	.markdown-body :global(code) {
		background: var(--ui-hover);
		border-radius: var(--ui-r-chip);
		padding: 0 var(--ui-space-1);
		font-family: var(--ui-font-mono);
		font-size: 0.92em;
	}

	.markdown-body :global(pre) {
		margin: 0 0 var(--ui-space-3);
		background: var(--ui-hover);
		border-radius: var(--ui-r-control);
		padding: var(--ui-space-3);
		overflow-x: auto;
	}

	.markdown-body :global(pre code) {
		background: none;
		padding: 0;
		font-size: var(--ui-fs-xs);
		line-height: 1.5;
	}

	.markdown-body :global(blockquote) {
		margin: 0 0 var(--ui-space-3);
		border-left: 2px solid var(--ui-line-strong);
		padding-left: var(--ui-space-3);
		color: var(--ui-fg-muted);
	}

	.markdown-body :global(a) {
		color: var(--ui-accent);
		text-decoration: underline;
		text-underline-offset: 0.15em;
		cursor: pointer;
	}

	.markdown-body :global(hr) {
		margin: var(--ui-space-4) 0;
		border: 0;
		border-top: 1px solid var(--ui-line);
	}

	.markdown-body :global(img) {
		max-width: 100%;
		border-radius: var(--ui-r-chip);
		cursor: zoom-in;
	}

	.markdown-body :global(table) {
		border-collapse: collapse;
		margin: 0 0 var(--ui-space-3);
	}

	.markdown-body :global(th),
	.markdown-body :global(td) {
		border: 1px solid var(--ui-line);
		padding: var(--ui-space-1) var(--ui-space-2);
		text-align: left;
		white-space: nowrap;
	}
</style>
