<script lang="ts">
	import Button from "@ku6epxboctuk/ui-kit/components/Button.svelte";
	import IconButton from "@ku6epxboctuk/ui-kit/components/IconButton.svelte";
	import Modal from "@ku6epxboctuk/ui-kit/components/Modal.svelte";
	import TextInput from "@ku6epxboctuk/ui-kit/components/TextInput.svelte";
	import ScopeCreateDialog from "#lib/components/task/ScopeCreateDialog.svelte";
	import ErrorNote from "#lib/components/ui/ErrorNote.svelte";
	import type { TaskStore } from "#lib/state/tasks/tasks.svelte.ts";
	import type { ProjectStore } from "#lib/state/workspace/projects.svelte.ts";
	import type { ScopeStore } from "#lib/state/workspace/scopes.svelte.ts";
	import { scopeTotal } from "#lib/tasks/presentation/counts.ts";
	import { messageOf } from "#lib/tasks/presentation/display.ts";
	import { INBOX_PROJECT_ID, type Project } from "#lib/types.ts";
	import Plus from "~icons/lucide/plus";
	import Trash2 from "~icons/lucide/trash-2";

	interface Props {
		open: boolean;
		project: Project | null;
		projects: ProjectStore;
		scopes: ScopeStore;
		tasks: TaskStore;
		onclose: () => void;
	}

	let { open, project, projects, scopes, tasks, onclose }: Props = $props();

	let name = $state("");
	let repo = $state("");
	let creatingScope = $state(false);
	let failure = $state<string | null>(null);
	let saving = $state(false);
	let confirmingId = $state<number | null>(null);
	let lastProjectId: string | null = null;

	const projectScopes = $derived(
		project === null ? [] : scopes.listFor(project.id),
	);

	$effect(() => {
		const id = project?.id ?? null;
		if (id === lastProjectId) return;
		lastProjectId = id;
		name = project?.name ?? "";
		repo = project?.repo ?? "";
		creatingScope = false;
		failure = null;
		confirmingId = null;
	});

	async function run(work: () => Promise<unknown>) {
		saving = true;
		failure = null;
		try {
			await work();
		} catch (error) {
			failure = messageOf(error);
		} finally {
			saving = false;
		}
	}

	function renameProject() {
		const current = project;
		if (current === null) return;
		const clean = name.trim();
		if (clean === "" || clean === current.name) return;
		void run(() => projects.rename(current.id, clean));
	}

	function saveRepo() {
		const current = project;
		if (current === null) return;
		const clean = repo.trim();
		void run(() => projects.setRepo(current.id, clean === "" ? null : clean));
	}

	function toggleArchived() {
		const current = project;
		if (current === null) return;
		void run(() =>
			projects.setArchived(current.id, current.archived_at === null),
		);
	}

	async function addScope(name: string) {
		const current = project;
		if (current === null) return;
		await run(() => scopes.create({ project_id: current.id, name }));
	}

	function renameScope(id: number, event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const clean = input.value.trim();
		const scope = projectScopes.find((item) => item.id === id);
		if (clean === "" || scope === undefined || clean === scope.name) {
			input.value = scope?.name ?? "";
			return;
		}
		void run(() => scopes.rename(id, clean));
	}

	function removeScope(id: number) {
		void run(async () => {
			await scopes.destroy(id);
			tasks.clearScope(id);
			confirmingId = null;
		});
	}
</script>

<Modal {open} title="Project settings" {onclose}>
	{#if project !== null}
		<section class="settings-section">
			<h3>Project</h3>
			<label class="field">
				Name
				<div class="inline">
					<TextInput
						bind:value={name}
						data-role="inline-input"
						aria-label="Project name"
					/>
					<Button
						type="button"
						onclick={renameProject}
						disabled={saving ||
							name.trim() === project.name ||
							name.trim() === ""}
					>
						Save
					</Button>
				</div>
			</label>
			<div class="identity">
				<div><span>ID</span><code>{project.id}</code></div>
				<div><span>Slug</span><code>{project.slug}</code></div>
				<div><span>Prefix</span><code>{project.prefix}</code></div>
			</div>
			<p class="field-hint">
				The id is the stable project_id and the address in links. Renaming
				changes the name and slug. Archiving adds -ARCHn to the slug and prefix
				so a new project can reuse them.
			</p>
			{#if project.id !== INBOX_PROJECT_ID}
				<label class="field">
					Repository
					<div class="inline">
						<TextInput
							bind:value={repo}
							data-role="inline-input"
							aria-label="Project repository"
							placeholder="github.com/owner/repo"
						/>
						<Button
							type="button"
							onclick={saveRepo}
							disabled={saving || repo.trim() === (project.repo ?? "")}
						>
							Save
						</Button>
					</div>
					<span class="field-hint">
						Lets the CLI match this project by the git origin. Optional.
					</span>
				</label>
				<Button
					data-role="archive-toggle"
					type="button"
					onclick={toggleArchived}
					disabled={saving}
				>
					{project.archived_at === null ? "Archive project" : "Restore project"}
				</Button>
			{/if}
		</section>

		<section class="settings-section">
			<h3>Scopes</h3>
			{#if projectScopes.length === 0}
				<p class="scope-hint">
					No scopes yet. Add one to start triaging tasks.
				</p>
			{/if}
			<ul class="scope-list">
				{#each projectScopes as scope (scope.id)}
					<li class="scope-item">
						<TextInput
							value={scope.name}
							data-role="scope-input"
							aria-label={`Rename ${scope.name}`}
							onchange={(event) => renameScope(scope.id, event)}
						/>
						<span class="scope-count">
							{scopeTotal(scope)}
						</span>
						{#if confirmingId === scope.id}
							<span class="scope-warning">
								{scopeTotal(scope)}
								tasks will become unassigned
							</span>
							<Button
								variant="danger"
								type="button"
								onclick={() => removeScope(scope.id)}
								disabled={saving}
							>
								Confirm
							</Button>
							<Button type="button" onclick={() => (confirmingId = null)}>
								Cancel
							</Button>
						{:else}
							<IconButton
								label={`Delete ${scope.name}`}
								onclick={() => (confirmingId = scope.id)}
							>
								<Trash2 />
							</IconButton>
						{/if}
					</li>
				{/each}
			</ul>
			<Button
				data-role="scope-add"
				type="button"
				onclick={() => (creatingScope = true)}
				aria-label="Add scope"
			>
				{#snippet icon()}
					<Plus />
				{/snippet}
				Add scope
			</Button>
		</section>

		<ErrorNote message={failure} />
	{/if}
</Modal>

<ScopeCreateDialog
	open={creatingScope}
	oncreate={addScope}
	onclose={() => (creatingScope = false)}
/>

<style>
	.settings-section {
		margin-bottom: var(--ui-space-5);
	}

	.settings-section h3 {
		margin: 0 0 var(--ui-space-3);
		font-size: var(--ui-fs-xs);
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--ui-fg-muted);
	}

	.field {
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-2);
		font-size: var(--ui-fs-xs);
		font-weight: 600;
		color: var(--ui-fg-muted);
		margin-bottom: var(--ui-space-3);
	}

	.inline,
	.scope-item {
		display: flex;
		align-items: center;
		gap: var(--ui-space-2);
	}

	.field-hint {
		font-weight: 400;
		line-height: 1.5;
	}

	.identity {
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-1);
		font-size: var(--ui-fs-xs);
	}

	.identity div {
		display: flex;
		justify-content: space-between;
		gap: var(--ui-space-2);
	}

	.identity span {
		color: var(--ui-fg-muted);
	}

	.scope-hint {
		margin: 0 0 var(--ui-space-3);
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
		line-height: 1.5;
	}

	.scope-list {
		list-style: none;
		margin: 0 0 var(--ui-space-3);
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-2);
	}

	.scope-count {
		min-width: 1.5rem;
		text-align: right;
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
		font-variant-numeric: tabular-nums;
	}

	.scope-warning {
		color: var(--ui-accent-ink);
		font-size: var(--ui-fs-xs);
	}
</style>
