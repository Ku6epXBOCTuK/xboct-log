<script lang="ts">
	import Button from "@ku6epxboctuk/ui-kit/components/Button.svelte";
	import Modal from "@ku6epxboctuk/ui-kit/components/Modal.svelte";
	import TextInput from "@ku6epxboctuk/ui-kit/components/TextInput.svelte";
	import ErrorNote from "#lib/components/ui/ErrorNote.svelte";
	import {
		projectPrefixError,
		repoError,
		slugifyProjectId,
	} from "#lib/projects/create.ts";
	import type { ProjectStore } from "#lib/state/workspace/projects.svelte.ts";
	import { messageOf } from "#lib/tasks/presentation/display.ts";

	interface Props {
		open: boolean;
		projects: ProjectStore;
		onclose: () => void;
	}

	let { open, projects, onclose }: Props = $props();

	let name = $state("");
	let prefix = $state("");
	let repo = $state("");
	let creating = $state(false);
	let failure = $state<string | null>(null);
	let nameInput: HTMLInputElement | undefined = $state();
	let wasOpen = false;

	const slug = $derived(slugifyProjectId(name));
	const prefixTaken = $derived(
		projects.all.some(
			(project) => project.prefix.toUpperCase() === prefix.trim().toUpperCase(),
		),
	);

	$effect(() => {
		if (open && !wasOpen) {
			wasOpen = true;
			name = "";
			prefix = "";
			repo = "";
			failure = null;
			return;
		}
		if (!open) wasOpen = false;
	});

	$effect(() => {
		if (open && nameInput !== undefined) nameInput.focus();
	});

	function onPrefixInput(value: string) {
		prefix = value.toUpperCase();
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		failure = null;

		const cleanName = name.trim();
		const cleanPrefix = prefix.trim().toUpperCase();
		const cleanRepo = repo.trim();

		if (cleanName === "") {
			failure = "Project name is required";
			return;
		}
		const prefixError = projectPrefixError(cleanPrefix);
		if (prefixError !== null) {
			failure = prefixError;
			return;
		}
		if (prefixTaken) {
			failure = `Prefix "${cleanPrefix}" is already taken`;
			return;
		}
		const repositoryError = repoError(cleanRepo);
		if (repositoryError !== null) {
			failure = repositoryError;
			return;
		}

		creating = true;
		try {
			await projects.create({
				name: cleanName,
				prefix: cleanPrefix,
				repo: cleanRepo === "" ? null : cleanRepo,
			});
			onclose();
		} catch (error) {
			failure = messageOf(error);
		} finally {
			creating = false;
		}
	}
</script>

<Modal {open} title="New project" {onclose}>
	<form class="project-create" onsubmit={submit}>
		<label class="field">
			Name
			<TextInput
				bind:element={nameInput}
				bind:value={name}
				placeholder="My best project"
				aria-label="Project name"
			/>
			<span class="hint">
				Shown in the sidebar and used as the address
				{slug === "" ? "of the project" : `"${slug}"`}. Renaming the project
				updates the address. A stable key is generated for the project_id
				parameter and cannot be changed later.
			</span>
		</label>

		<label class="field">
			Prefix
			<TextInput
				value={prefix}
				placeholder="MYPROJ"
				maxlength={6}
				aria-label="Project prefix"
				oninput={(event) => onPrefixInput(event.currentTarget.value)}
			/>
			<span class="hint">
				1-6 uppercase letters or digits. It starts every task id, like
				{prefix.trim() === "" ? "MCPG-42" : `${prefix.trim()}-42`}. Archiving
				adds an -ARCHn suffix and frees the original prefix for a new project.
			</span>
		</label>

		<label class="field">
			Repository
			<TextInput
				value={repo}
				placeholder="github.com/owner/repo"
				aria-label="Project repository"
				oninput={(event) => (repo = event.currentTarget.value)}
			/>
			<span class="hint">
				Optional. Lets the CLI match this project by the git origin and tells an
				issue import where to look.
			</span>
		</label>

		<ErrorNote message={failure} />

		<div class="actions" data-bar="dialog-actions">
			<Button variant="primary" type="submit" disabled={creating}>
				{creating ? "creating…" : "Create"}
			</Button>
			<Button type="button" onclick={onclose}>Cancel</Button>
		</div>
	</form>
</Modal>

<style>
	.project-create {
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-4);
	}

	.hint {
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
		font-weight: 400;
		line-height: 1.5;
	}

	.actions {
		display: flex;
		gap: var(--ui-space-2);
		margin-top: var(--ui-space-2);
	}
</style>
