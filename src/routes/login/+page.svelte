<script lang="ts">
	import Button from "@ku6epxboctuk/ui-kit/components/Button.svelte";
	import TextInput from "@ku6epxboctuk/ui-kit/components/TextInput.svelte";
	import { login, sessionUsername } from "#lib/api/auth/session.ts";
	import SessionControl from "#lib/components/auth/SessionControl.svelte";
	import ErrorNote from "#lib/components/ui/ErrorNote.svelte";
	import { messageOf } from "#lib/tasks/presentation/display.ts";
	import { goto } from "$app/navigation";
	import { resolve } from "$app/paths";
	import { page } from "$app/state";

	const auth = $derived(page.data.auth);
	const signedIn = $derived(sessionUsername(auth) !== null);

	let username = $state("");
	let password = $state("");
	let failure = $state<string | null>(null);
	let submitting = $state(false);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		failure = null;
		submitting = true;
		try {
			await login(username.trim(), password);
			await goto(resolve("/"), { replace: true, refreshAll: true });
		} catch (error) {
			failure = messageOf(error);
		} finally {
			submitting = false;
		}
	}
</script>

<main class="login-shell">
	{#if signedIn}
		<div class="login-card">
			<h1>Current account</h1>
			<SessionControl {auth} variant="login" />
		</div>
	{:else}
		<form class="login-card" onsubmit={submit}>
			<h1>Sign in</h1>
			<p>Enter your xboct-log account.</p>
			<label>
				Username
				<TextInput bind:value={username} autocomplete="username" required />
			</label>
			<label>
				Password
				<TextInput
					type="password"
					bind:value={password}
					autocomplete="current-password"
					required
				/>
			</label>
			<ErrorNote message={failure} />
			<Button type="submit" disabled={submitting}>
				{submitting ? "Signing in..." : "Sign in"}
			</Button>
		</form>
	{/if}
</main>

<style>
	.login-shell {
		display: grid;
		place-items: center;
		height: 100dvh;
		background: var(--ui-bg);
	}

	.login-card {
		display: grid;
		gap: 1rem;
		width: min(28rem, 100%);
		padding: 2rem;
		border: 1px solid color-mix(in oklch, var(--ui-fg) 10%, transparent);
		border-radius: 0.75rem;
	}

	h1 {
		margin: 0;
	}

	p {
		margin: 0;
	}
</style>
