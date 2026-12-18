<script lang="ts">
	import Button from "@ku6epxboctuk/ui-kit/components/Button.svelte";
	import { onMount } from "svelte";
	import {
		decideConsent,
		fetchConsent,
		type OAuthConsent,
	} from "#lib/api/auth/oauth.ts";
	import ErrorNote from "#lib/components/ui/ErrorNote.svelte";
	import { messageOf } from "#lib/tasks/presentation/display.ts";
	import { page } from "$app/state";

	const requestId = $derived(page.url.searchParams.get("request_id"));
	let consent = $state<OAuthConsent | null>(null);
	let failure = $state<string | null>(null);
	let loading = $state(true);
	let submitting = $state<"allow" | "deny" | null>(null);

	async function load() {
		if (requestId === null || requestId === "") {
			failure = "Missing authorization request.";
			loading = false;
			return;
		}
		try {
			consent = await fetchConsent(requestId);
		} catch (error) {
			failure = messageOf(error);
		} finally {
			loading = false;
		}
	}

	async function decide(allow: boolean) {
		if (requestId === null || submitting !== null) return;
		submitting = allow ? "allow" : "deny";
		failure = null;
		try {
			const result = await decideConsent(requestId, allow);
			window.location.assign(result.redirectTo);
		} catch (error) {
			failure = messageOf(error);
			submitting = null;
		}
	}

	onMount(() => {
		void load();
	});
</script>

<main class="consent-shell">
	<section class="consent-card" data-testid="oauth-consent">
		<h1>Authorize access</h1>
		{#if loading}
			<p>Loading request...</p>
		{:else if consent !== null}
			<p>
				<strong data-testid="oauth-consent-client">{consent.clientName}</strong>
				wants to connect to your xboct-log account.
			</p>
			<dl>
				<div>
					<dt>Redirects to</dt>
					<dd>{consent.redirectHost}</dd>
				</div>
				<div>
					<dt>Access</dt>
					<dd>{consent.scope}</dd>
				</div>
				<div>
					<dt>Resource</dt>
					<dd>{consent.resource}</dd>
				</div>
			</dl>
			<p class="hint">
				This grants the client MCP access with your account permissions. You can
				disconnect it later in Account.
			</p>
			<div class="actions">
				<Button
					disabled={submitting !== null}
					loading={submitting === "allow"}
					onclick={() => decide(true)}
					data-testid="oauth-consent-allow"
				>
					Allow
				</Button>
				<Button
					variant="ghost"
					disabled={submitting !== null}
					loading={submitting === "deny"}
					onclick={() => decide(false)}
					data-testid="oauth-consent-deny"
				>
					Deny
				</Button>
			</div>
		{/if}
		<ErrorNote message={failure} />
	</section>
</main>

<style>
	.consent-shell {
		display: grid;
		place-items: center;
		height: 100dvh;
		padding: var(--ui-space-4);
		background: var(--ui-bg);
	}

	.consent-card {
		display: grid;
		gap: 1rem;
		width: min(30rem, 100%);
		padding: 2rem;
		border: 1px solid color-mix(in oklch, var(--ui-fg) 10%, transparent);
		border-radius: 0.75rem;
		background: var(--ui-panel);
	}

	h1 {
		margin: 0;
	}

	p {
		margin: 0;
	}

	.hint {
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-sm);
	}

	dl {
		display: grid;
		gap: 0.5rem;
		margin: 0;
	}

	dl div {
		display: grid;
		gap: 0.125rem;
	}

	dt {
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}

	dd {
		margin: 0;
		overflow-wrap: anywhere;
	}

	.actions {
		display: flex;
		gap: var(--ui-space-2);
	}
</style>
