<script lang="ts">
	import Button from "@ku6epxboctuk/ui-kit/components/Button.svelte";
	import ConfirmDialog from "@ku6epxboctuk/ui-kit/components/ConfirmDialog.svelte";
	import TextInput from "@ku6epxboctuk/ui-kit/components/TextInput.svelte";
	import { onMount } from "svelte";
	import type { AccountSummary } from "#lib/api/auth/accounts.ts";
	import { sessionUsername } from "#lib/api/auth/session.ts";
	import AppBar from "#lib/components/layout/AppBar.svelte";
	import ErrorNote from "#lib/components/ui/ErrorNote.svelte";
	import { createUsersPage } from "#lib/state/users/users-page.svelte.ts";
	import { goto } from "$app/navigation";
	import { resolve } from "$app/paths";
	import { page } from "$app/state";

	type Confirmation = "reset" | "sessions" | "tokens";

	const auth = $derived(page.data.auth);
	const currentUsername = $derived(sessionUsername(auth));
	const users = createUsersPage({
		currentUsername: () => currentUsername,
		onSignedOut: () =>
			goto(resolve("/login"), { replace: true, refreshAll: true }),
	});

	let createUsername = $state("");
	let createPassword = $state("");
	let createRole = $state<AccountSummary["role"]>("member");
	let resetPassword = $state("");
	let confirmation = $state<Confirmation | null>(null);

	async function createSubmit(event: SubmitEvent) {
		event.preventDefault();
		const username = createUsername.trim();
		if (username === "" || createPassword === "") return;
		const ok = await users.create({
			username,
			password: createPassword,
			role: createRole,
		});
		if (ok) {
			createUsername = "";
			createPassword = "";
			createRole = "member";
		}
	}

	function selectUser(username: string) {
		resetPassword = "";
		confirmation = null;
		void users.select(username);
	}

	function askReset(event: SubmitEvent) {
		event.preventDefault();
		if (users.selected === null || resetPassword === "") return;
		confirmation = "reset";
	}

	async function confirmAction() {
		const username = users.selected;
		const action = confirmation;
		if (username === null || action === null) return;
		try {
			if (action === "reset") {
				const ok = await users.resetPassword(username, resetPassword);
				if (ok) resetPassword = "";
			} else if (action === "sessions") {
				await users.revokeSessions(username);
			} else {
				await users.revokeTokens(username);
			}
		} finally {
			confirmation = null;
		}
	}

	function formatTimestamp(seconds: number): string {
		return new Date(seconds * 1000).toLocaleString();
	}

	onMount(() => {
		void users.load();
	});
</script>

<section class="users-page">
	<AppBar>
		{#snippet leading()}
			<h1>Users</h1>
			<span class="muted">Accounts and credentials</span>
		{/snippet}
	</AppBar>

	<div class="content">
		<ErrorNote message={users.error} />
		{#if users.notice !== null}
			<p class="notice" role="status" data-testid="users-notice">
				{users.notice}
			</p>
		{/if}

		<div class="grid">
			<section class="panel">
				<h2>Create user</h2>
				<form
					class="create-form"
					method="post"
					onsubmit={createSubmit}
					data-testid="user-create-form"
				>
					<label>
						Username
						<TextInput
							bind:value={createUsername}
							autocomplete="off"
							required
							data-testid="user-create-username"
						/>
					</label>
					<label>
						Password
						<TextInput
							type="password"
							bind:value={createPassword}
							autocomplete="new-password"
							required
							data-testid="user-create-password"
						/>
					</label>
					<label>
						Role
						<select bind:value={createRole} data-testid="user-create-role">
							<option value="member">member</option>
							<option value="admin">admin</option>
						</select>
					</label>
					<Button
						type="submit"
						variant="primary"
						loading={users.isBusy("create")}
						disabled={users.busy !== null}
						data-testid="user-create-submit"
					>
						Create user
					</Button>
				</form>
			</section>

			<section class="panel">
				<h2>Accounts</h2>
				{#if !users.loaded}
					<p class="empty">Loading...</p>
				{:else if users.accounts.length === 0}
					<p class="empty">No accounts.</p>
				{:else}
					<ul class="user-list" data-testid="user-list">
						{#each users.accounts as account (account.username)}
							<li>
								<button
									type="button"
									class="user-row"
									class:active={users.selected === account.username}
									onclick={() => selectUser(account.username)}
									data-testid="user-row"
								>
									<strong>{account.username}</strong>
									<span class="meta">{account.role}</span>
								</button>
							</li>
						{/each}
					</ul>
				{/if}
			</section>
		</div>

		{#if users.selected !== null}
			<section class="panel details" data-testid="user-details">
				<div class="details-head">
					<h2>{users.selected}</h2>
					{#if users.details !== null}
						<span class="meta">{users.details.role}</span>
					{/if}
				</div>

				{#if users.loadingDetails && users.details === null}
					<p class="empty">Loading...</p>
				{:else if users.details !== null}
					<div class="facts">
						<div>
							<h3>Projects</h3>
							{#if users.details.projects.length === 0}
								<p class="meta">No project grants.</p>
							{:else}
								<ul class="plain-list" data-testid="user-projects">
									{#each users.details
										.projects as grant (`${grant.projectId}-${grant.role}`)}
										<li>
											<strong>{grant.projectId}</strong>
											<span class="meta">{grant.role}</span>
										</li>
									{/each}
								</ul>
							{/if}
						</div>
						<div>
							<h3>Sessions</h3>
							{#if users.details.sessions.length === 0}
								<p class="meta" data-testid="user-sessions-empty">
									No active sessions.
								</p>
							{:else}
								<ul class="plain-list" data-testid="user-sessions">
									{#each users.details.sessions as session (session.id)}
										<li>
											<span>
												Created {formatTimestamp(session.createdAt)}
											</span>
											<span class="meta">
												expires {formatTimestamp(session.expiresAt)}
											</span>
										</li>
									{/each}
								</ul>
							{/if}
						</div>
						<div>
							<h3>Machine tokens</h3>
							{#if users.details.tokens.length === 0}
								<p class="meta" data-testid="user-tokens-empty">
									No machine tokens.
								</p>
							{:else}
								<ul class="plain-list" data-testid="user-tokens">
									{#each users.details.tokens as token (token.id)}
										<li>
											<strong>{token.name}</strong>
											<span class="meta">
												created {formatTimestamp(token.createdAt)}
											</span>
										</li>
									{/each}
								</ul>
							{/if}
						</div>
						<div>
							<h3>Connected apps</h3>
							{#if users.details.apps.length === 0}
								<p class="meta" data-testid="user-apps-empty">
									No connected apps.
								</p>
							{:else}
								<ul class="plain-list" data-testid="user-apps">
									{#each users.details.apps as app (app.clientId)}
										<li>
											<strong>{app.clientName}</strong>
											<span class="meta">
												{app.authorizations}
												{app.authorizations === 1
													? "authorization"
													: "authorizations"}
												- last used {formatTimestamp(app.lastUsedAt)}
											</span>
										</li>
									{/each}
								</ul>
							{/if}
						</div>
					</div>

					<div class="actions">
						<form class="reset-form" method="post" onsubmit={askReset}>
							<label>
								New password
								<TextInput
									type="password"
									bind:value={resetPassword}
									autocomplete="new-password"
									data-testid="user-reset-password"
								/>
							</label>
							<Button
								type="submit"
								variant="secondary"
								disabled={users.busy !== null || resetPassword === ""}
								data-testid="user-reset-submit"
							>
								Reset password
							</Button>
						</form>
						<div class="revoke-actions">
							<Button
								variant="ghost-danger"
								disabled={users.busy !== null}
								loading={users.isBusy("sessions")}
								onclick={() => (confirmation = "sessions")}
								data-testid="user-revoke-sessions"
							>
								Revoke sessions
							</Button>
							<Button
								variant="ghost-danger"
								disabled={users.busy !== null}
								loading={users.isBusy("tokens")}
								onclick={() => (confirmation = "tokens")}
								data-testid="user-revoke-tokens"
							>
								Revoke tokens and OAuth grants
							</Button>
						</div>
					</div>
				{/if}
			</section>
		{/if}
	</div>
</section>

{#if confirmation !== null && users.selected !== null}
	<ConfirmDialog
		open={true}
		title={confirmation === "reset"
			? "Reset password"
			: confirmation === "sessions"
				? "Revoke sessions"
				: "Revoke tokens and OAuth grants"}
		body={confirmation === "reset"
			? `Reset the password of ${users.selected} and revoke every session, token and connected app of that account.`
			: confirmation === "sessions"
				? `Revoke every active session of ${users.selected}.`
				: `Revoke every machine token and connected OAuth app of ${users.selected}.`}
		confirmLabel={confirmation === "reset"
			? "Reset password"
			: confirmation === "sessions"
				? "Revoke sessions"
				: "Revoke tokens and OAuth grants"}
		disabled={users.busy !== null}
		onconfirm={() => void confirmAction()}
		oncancel={() => {
			if (users.busy === null) confirmation = null;
		}}
	/>
{/if}

<style>
	.users-page {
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

	.notice {
		margin: 0;
		padding: var(--ui-space-2) var(--ui-space-3);
		border: 1px solid var(--ui-line);
		border-radius: var(--ui-r-control);
		background: var(--ui-success-surface);
		color: var(--ui-fg);
		font-size: var(--ui-fs-sm);
	}

	.grid {
		display: grid;
		grid-template-columns: minmax(18rem, 24rem) minmax(18rem, 1fr);
		gap: var(--ui-space-4);
		align-items: start;
	}

	.panel {
		display: grid;
		gap: var(--ui-space-3);
		padding: var(--ui-space-3);
		border: 1px solid var(--ui-line);
		border-radius: var(--ui-r-panel);
		background: var(--ui-panel);
		min-width: 0;
	}

	.panel h2,
	.panel h3 {
		margin: 0;
	}

	.panel h2 {
		font-size: var(--ui-fs-lg);
	}

	.panel h3 {
		font-size: var(--ui-fs-sm);
		color: var(--ui-fg-muted);
	}

	.create-form,
	.reset-form {
		display: grid;
		gap: var(--ui-space-2);
	}

	.create-form label,
	.reset-form label {
		display: grid;
		gap: var(--ui-space-1);
		font-size: var(--ui-fs-sm);
	}

	.create-form select {
		min-height: var(--ui-control-h-md);
		border: 1px solid var(--ui-field-line);
		border-radius: var(--ui-r-control);
		background: var(--ui-field);
		color: var(--ui-fg);
		padding: 0 var(--ui-space-2);
	}

	.user-list,
	.plain-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: var(--ui-space-1);
	}

	.user-row {
		width: 100%;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--ui-space-2);
		padding: var(--ui-space-2);
		border-radius: var(--ui-r-control);
		text-align: left;
		color: var(--ui-fg);
	}

	.user-row:hover {
		background: var(--ui-hover);
	}

	.user-row.active {
		background: var(--ui-selected);
	}

	.meta {
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
	}

	.details-head {
		display: flex;
		align-items: baseline;
		gap: var(--ui-space-2);
	}

	.facts {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(14rem, 1fr));
		gap: var(--ui-space-3);
	}

	.facts > div {
		display: grid;
		gap: var(--ui-space-1);
		align-content: start;
		min-width: 0;
	}

	.plain-list li {
		display: grid;
		gap: 0.125rem;
		padding: var(--ui-space-2);
		border: 1px solid var(--ui-line);
		border-radius: var(--ui-r-control);
		background: var(--ui-bg-muted);
		overflow-wrap: anywhere;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		align-items: end;
		justify-content: space-between;
		gap: var(--ui-space-3);
		padding-top: var(--ui-space-2);
		border-top: 1px solid var(--ui-line);
	}

	.reset-form {
		grid-template-columns: minmax(12rem, 18rem) auto;
		align-items: end;
	}

	.revoke-actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--ui-space-2);
	}

	.empty {
		margin: 0;
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-sm);
	}

	@media (max-width: 820px) {
		.grid {
			grid-template-columns: 1fr;
		}

		.reset-form {
			grid-template-columns: 1fr;
		}
	}
</style>
