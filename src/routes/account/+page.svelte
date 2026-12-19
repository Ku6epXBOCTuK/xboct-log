<script lang="ts">
	import Button from "@ku6epxboctuk/ui-kit/components/Button.svelte";
	import { onMount } from "svelte";
	import {
		fetchConnectedApps,
		type OAuthConnectedApp,
		revokeConnectedApp,
	} from "#lib/api/auth/oauth.ts";
	import PasswordChangeForm from "#lib/components/account/PasswordChangeForm.svelte";
	import AppBar from "#lib/components/layout/AppBar.svelte";
	import ErrorNote from "#lib/components/ui/ErrorNote.svelte";
	import { messageOf } from "#lib/tasks/presentation/display.ts";
	import { page } from "$app/state";

	const auth = $derived(page.data.auth);
	const available = $derived(auth.mode === "required");
	let apps = $state<OAuthConnectedApp[]>([]);
	let loading = $state(true);
	let revoking = $state<string | null>(null);
	let failure = $state<string | null>(null);

	async function load() {
		if (!available) {
			loading = false;
			return;
		}
		try {
			const result = await fetchConnectedApps();
			apps = result.apps;
		} catch (error) {
			failure = messageOf(error);
		} finally {
			loading = false;
		}
	}

	async function disconnect(app: OAuthConnectedApp) {
		if (revoking !== null) return;
		revoking = app.clientId;
		failure = null;
		try {
			await revokeConnectedApp(app.clientId);
			apps = apps.filter((item) => item.clientId !== app.clientId);
		} catch (error) {
			failure = messageOf(error);
		} finally {
			revoking = null;
		}
	}

	function formatTimestamp(seconds: number): string {
		return new Date(seconds * 1000).toLocaleString();
	}

	onMount(() => {
		void load();
	});
</script>

<section class="account-page">
	<AppBar>
		{#snippet leading()}
			<h1>Account</h1>
			<span class="muted">Connected MCP clients</span>
		{/snippet}
	</AppBar>

	<div class="content">
		{#if !available}
			<p class="empty">
				Connected apps are available when account authentication is enabled.
			</p>
		{:else}
			<PasswordChangeForm onchanged={load} />
			<section class="apps-section">
				<h2>Connected MCP clients</h2>
				{#if loading}
					<p class="empty">Loading...</p>
				{:else if apps.length === 0}
					<p class="empty" data-testid="oauth-empty">
						No MCP clients are connected to this account.
					</p>
				{:else}
					<ul class="apps" data-testid="oauth-apps">
						{#each apps as app (app.clientId)}
							<li class="app" data-testid="oauth-app">
								<div class="app-info">
									<strong class="app-name">{app.clientName}</strong>
									<span class="app-meta">
										{app.authorizations}
										{app.authorizations === 1
											? "authorization"
											: "authorizations"}
										- last used {formatTimestamp(app.lastUsedAt)}
									</span>
									<span class="app-meta">
										Connected {formatTimestamp(app.connectedAt)}
									</span>
								</div>
								<Button
									variant="ghost"
									size="sm"
									loading={revoking === app.clientId}
									disabled={revoking !== null}
									onclick={() => disconnect(app)}
									data-testid="oauth-revoke"
								>
									Disconnect
								</Button>
							</li>
						{/each}
					</ul>
				{/if}
			</section>
		{/if}
		<ErrorNote message={failure} />
	</div>
</section>

<style>
	.account-page {
		flex: 1 1 auto;
		min-width: 0;
		display: flex;
		flex-direction: column;
		height: 100%;
		overflow: auto;
		background: var(--ui-bg);
	}

	.content {
		display: grid;
		gap: var(--ui-space-4);
		padding: var(--ui-space-3) var(--app-edge-pad) var(--ui-space-4);
	}

	.apps-section {
		display: grid;
		gap: var(--ui-space-2);
		max-width: 48rem;
	}

	.apps-section h2 {
		margin: 0;
		font-size: var(--ui-fs-lg);
	}

	.empty {
		margin: 0;
		padding: var(--ui-space-6) 0;
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-sm);
	}

	.apps {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: var(--ui-space-2);
		max-width: 48rem;
	}

	.app {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--ui-space-3);
		padding: var(--ui-space-3);
		border: 1px solid var(--ui-line);
		border-radius: var(--ui-r-control);
		background: var(--ui-panel);
	}

	.app-info {
		display: grid;
		gap: 0.125rem;
		min-width: 0;
	}

	.app-name {
		overflow-wrap: anywhere;
	}

	.app-meta {
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
	}
</style>
