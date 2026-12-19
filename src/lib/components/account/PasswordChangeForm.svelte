<script lang="ts">
	import Button from "@ku6epxboctuk/ui-kit/components/Button.svelte";
	import TextInput from "@ku6epxboctuk/ui-kit/components/TextInput.svelte";
	import { changePassword } from "#lib/api/auth/session.ts";
	import ErrorNote from "#lib/components/ui/ErrorNote.svelte";
	import { messageOf } from "#lib/tasks/presentation/display.ts";

	interface Props {
		onchanged: () => Promise<void>;
	}

	let { onchanged }: Props = $props();

	let currentPassword = $state("");
	let newPassword = $state("");
	let saving = $state(false);
	let failure = $state<string | null>(null);
	let success = $state<string | null>(null);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (saving || currentPassword === "" || newPassword === "") return;
		failure = null;
		success = null;
		saving = true;
		try {
			await changePassword(currentPassword, newPassword);
			currentPassword = "";
			newPassword = "";
			success =
				"Password changed. Other sessions, machine tokens and connected apps were revoked.";
			await onchanged();
		} catch (error) {
			failure = messageOf(error);
		} finally {
			saving = false;
		}
	}
</script>

<section class="password-section" data-testid="password-change">
	<h2>Change password</h2>
	<form class="password-form" method="post" onsubmit={submit}>
		<label>
			Current password
			<TextInput
				type="password"
				bind:value={currentPassword}
				autocomplete="current-password"
				required
				data-testid="current-password"
			/>
		</label>
		<label>
			New password
			<TextInput
				type="password"
				bind:value={newPassword}
				autocomplete="new-password"
				required
				data-testid="new-password"
			/>
		</label>
		<Button
			type="submit"
			variant="primary"
			loading={saving}
			disabled={saving}
			data-testid="change-password-submit"
		>
			Change password
		</Button>
	</form>
	{#if success !== null}
		<p class="success" role="status" data-testid="password-changed">
			{success}
		</p>
	{/if}
	<ErrorNote message={failure} />
</section>

<style>
	.password-section {
		display: grid;
		gap: var(--ui-space-2);
		max-width: 48rem;
		padding: var(--ui-space-3);
		border: 1px solid var(--ui-line);
		border-radius: var(--ui-r-panel);
		background: var(--ui-panel);
	}

	h2 {
		margin: 0;
		font-size: var(--ui-fs-lg);
	}

	.password-form {
		display: grid;
		grid-template-columns: minmax(12rem, 1fr) minmax(12rem, 1fr) auto;
		align-items: end;
		gap: var(--ui-space-2);
	}

	label {
		display: grid;
		gap: var(--ui-space-1);
		font-size: var(--ui-fs-sm);
	}

	.success {
		margin: 0;
		padding: var(--ui-space-2) var(--ui-space-3);
		border: 1px solid var(--ui-line);
		border-radius: var(--ui-r-control);
		background: var(--ui-success-surface);
		font-size: var(--ui-fs-sm);
	}

	@media (max-width: 720px) {
		.password-form {
			grid-template-columns: 1fr;
		}
	}
</style>
