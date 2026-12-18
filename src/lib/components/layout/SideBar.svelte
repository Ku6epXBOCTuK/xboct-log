<script lang="ts">
	import IconButton from "@ku6epxboctuk/ui-kit/components/IconButton.svelte";
	import type { AuthState } from "#lib/api/auth/session.ts";
	import SessionControl from "#lib/components/auth/SessionControl.svelte";
	import ProjectSection from "#lib/components/projects/ProjectSection.svelte";
	import { useBoard } from "#lib/state/board.svelte.ts";
	import { page } from "$app/state";
	import ChevronDown from "~icons/lucide/chevron-down";
	import ChevronUp from "~icons/lucide/chevron-up";
	import BackupControl from "./BackupControl.svelte";
	import BrandMark from "./BrandMark.svelte";
	import PrimaryNav from "./PrimaryNav.svelte";

	let { auth }: { auth: AuthState } = $props();

	const { stats, ui } = useBoard();

	const standalonePage = $derived(
		page.url.pathname === "/backups" ||
			page.url.pathname === "/tags" ||
			page.url.pathname === "/account",
	);
</script>

<aside class="sidebar">
	<div class="sidebar-head">
		<BrandMark compact />
		<div class="sidebar-actions">
			<IconButton
				label={ui.navCollapsed ? "Show all pages" : "Show pinned pages"}
				expanded={!ui.navCollapsed}
				data-testid="nav-mode-toggle"
				onclick={() => ui.setNavCollapsed(!ui.navCollapsed)}
			>
				{#if ui.navCollapsed}
					<ChevronDown />
				{:else}
					<ChevronUp />
				{/if}
			</IconButton>
		</div>
	</div>
	<PrimaryNav
		taskCount={stats.activeTasks}
		inProgressCount={stats.inProgress}
		collapsed={ui.navCollapsed}
	/>
	{#if !standalonePage}
		<div class="sidebar-scroll">
			<ProjectSection />
		</div>
	{/if}
	<BackupControl />
	<SessionControl {auth} />
</aside>

<style>
	.sidebar {
		width: var(--app-sidebar-w);
		min-width: var(--app-sidebar-w);
		display: flex;
		flex-direction: column;
		padding: var(--app-edge-pad) var(--ui-space-3) var(--app-edge-pad);
		border-right: 1px solid var(--ui-line);
		background: var(--ui-bg-muted);
		overflow: hidden;
	}

	.sidebar-scroll {
		flex: 1 1 auto;
		min-height: 0;
		display: flex;
		flex-direction: column;
	}

	.sidebar-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--ui-space-2);
	}

	.sidebar-actions {
		display: flex;
		align-items: center;
		gap: var(--ui-space-1);
	}

	@media (max-width: 820px) {
		.sidebar {
			padding-inline: var(--ui-space-2);
		}
	}
</style>
