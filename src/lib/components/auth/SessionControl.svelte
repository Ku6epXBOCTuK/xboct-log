<script lang="ts">
	import Button from "@ku6epxboctuk/ui-kit/components/Button.svelte";
	import {
		type AuthState,
		logout,
		sessionRole,
		sessionUsername,
	} from "#lib/api/auth/session.ts";
	import ErrorNote from "#lib/components/ui/ErrorNote.svelte";
	import { messageOf } from "#lib/tasks/presentation/display.ts";
	import { goto } from "$app/navigation";
	import { resolve } from "$app/paths";

	interface Props {
		auth: AuthState;
		variant?: "sidebar" | "login";
	}

	let { auth, variant = "sidebar" }: Props = $props();

	const username = $derived(sessionUsername(auth));
	const role = $derived(sessionRole(auth));
	let leaving = $state(false);
	let failure = $state<string | null>(null);

	async function signOut() {
		if (leaving) return;
		leaving = true;
		failure = null;
		try {
			await logout();
		} catch (error) {
			failure = messageOf(error);
			leaving = false;
			return;
		}
		await goto(resolve("/login"), { replace: true, refreshAll: true });
	}
</script>

{#if username !== null}
	<div class="session" data-testid="session-control">
		<p class="identity" data-testid="session-username">
			{variant === "login" ? "Signed in as" : "Account"}
			<strong>{username}</strong>
		</p>
		{#if role !== null}
			<span class="role" data-testid="session-role">{role}</span>
		{/if}
		<Button
			variant="ghost"
			size="sm"
			loading={leaving}
			onclick={signOut}
			data-testid="sign-out"
		>
			{variant === "login" ? "Sign out and switch account" : "Sign out"}
		</Button>
		<ErrorNote message={failure} />
	</div>
{/if}

<style>
	.session {
		display: flex;
		flex-direction: column;
		align-items: stretch;
		gap: var(--ui-space-1);
		padding-top: var(--ui-space-2);
		border-top: 1px solid var(--ui-line);
	}

	.identity {
		margin: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.25em;
		font-size: var(--ui-fs-sm);
		color: var(--ui-fg-muted);
	}

	.identity strong {
		color: var(--ui-fg);
		font-weight: 600;
		overflow-wrap: anywhere;
	}

	.role {
		font-size: var(--ui-fs-xs);
		color: var(--ui-fg-muted);
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}
</style>
