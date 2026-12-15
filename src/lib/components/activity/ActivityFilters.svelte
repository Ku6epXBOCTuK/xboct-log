<script lang="ts">
	import Button from "@ku6epxboctuk/ui-kit/components/Button.svelte";
	import TextInput from "@ku6epxboctuk/ui-kit/components/TextInput.svelte";
	import FilterBlock from "#lib/components/filters/FilterBlock.svelte";
	import SingleSelect from "#lib/components/ui/select/SingleSelect.svelte";
	import type { Project } from "#lib/types.ts";
	import X from "~icons/lucide/x";

	interface Choice {
		key: string;
		label: string;
		value: string;
	}

	interface Props {
		projects: Project[];
		activeProject: string | null;
		source?: string;
		client?: string;
		actor?: string;
		op?: string;
		entity?: string;
		from?: string;
		to?: string;
		ops: string[];
		onproject: (value: string | null) => void;
	}

	let {
		projects,
		activeProject,
		source = $bindable(""),
		client = $bindable(""),
		actor = $bindable(""),
		op = $bindable(""),
		entity = $bindable(""),
		from = $bindable(""),
		to = $bindable(""),
		ops,
		onproject,
	}: Props = $props();

	const ANY_PROJECT: Choice = { key: "any", label: "Any project", value: "" };

	const ANY_SOURCE: Choice = { key: "any", label: "Any source", value: "" };
	const ANY_ENTITY: Choice = { key: "any", label: "Any entity", value: "" };

	const SOURCES: Choice[] = [
		ANY_SOURCE,
		{ key: "ui", label: "ui", value: "ui" },
		{ key: "mcp", label: "mcp", value: "mcp" },
		{ key: "cli", label: "cli", value: "cli" },
	];

	const ENTITIES: Choice[] = [
		ANY_ENTITY,
		{ key: "task", label: "task", value: "task" },
		{ key: "plan", label: "plan", value: "plan" },
		{ key: "document", label: "document", value: "document" },
		{ key: "project", label: "project", value: "project" },
		{ key: "scope", label: "scope", value: "scope" },
		{ key: "tag", label: "tag", value: "tag" },
	];

	const ANY_OP: Choice = { key: "any", label: "Any operation", value: "" };

	const projectChoices = $derived<Choice[]>([
		ANY_PROJECT,
		...projects.map((project) => ({
			key: project.id,
			label: project.name,
			value: project.id,
		})),
	]);

	const opChoices = $derived<Choice[]>([
		ANY_OP,
		...ops.map((name) => ({ key: name, label: name, value: name })),
	]);

	const projectSelected = $derived(
		projectChoices.find((choice) => choice.value === (activeProject ?? "")) ??
			ANY_PROJECT,
	);
	const sourceSelected = $derived(
		SOURCES.find((choice) => choice.value === source) ?? ANY_SOURCE,
	);
	const opSelected = $derived(
		opChoices.find((choice) => choice.value === op) ?? ANY_OP,
	);
	const entitySelected = $derived(
		ENTITIES.find((choice) => choice.value === entity) ?? ANY_ENTITY,
	);

	function clear() {
		source = "";
		client = "";
		actor = "";
		op = "";
		entity = "";
		from = "";
		to = "";
		onproject(null);
	}
</script>

<div class="filters">
	<FilterBlock
		label="project"
		active={activeProject !== null}
		onreset={() => onproject(null)}
	>
		<SingleSelect
			items={projectChoices}
			value={projectSelected}
			getKey={(choice) => choice.key}
			getLabel={(choice) => choice.label}
			onselect={(choice) =>
				onproject(choice.value === "" ? null : choice.value)}
			searchable
			searchPlaceholder="Search projects"
			ariaLabel="Filter by project"
		/>
	</FilterBlock>
	<FilterBlock
		label="source"
		active={source !== ""}
		onreset={() => (source = "")}
	>
		<SingleSelect
			items={SOURCES}
			value={sourceSelected}
			getKey={(choice) => choice.key}
			getLabel={(choice) => choice.label}
			onselect={(choice) => (source = choice.value)}
			ariaLabel="Filter by source"
		/>
	</FilterBlock>
	<FilterBlock
		label="client"
		active={client !== ""}
		onreset={() => (client = "")}
	>
		<label class="date-field">
			<span>Client</span>
			<TextInput class="date-input" bind:value={client} />
		</label>
	</FilterBlock>
	<FilterBlock label="actor" active={actor !== ""} onreset={() => (actor = "")}>
		<label class="date-field">
			<span>Actor</span>
			<TextInput class="date-input" bind:value={actor} />
		</label>
	</FilterBlock>
	<FilterBlock label="operation" active={op !== ""} onreset={() => (op = "")}>
		<SingleSelect
			items={opChoices}
			value={opSelected}
			getKey={(choice) => choice.key}
			getLabel={(choice) => choice.label}
			onselect={(choice) => (op = choice.value)}
			searchable
			searchPlaceholder="Search operations"
			ariaLabel="Filter by operation"
		/>
	</FilterBlock>
	<FilterBlock
		label="entity"
		active={entity !== ""}
		onreset={() => (entity = "")}
	>
		<SingleSelect
			items={ENTITIES}
			value={entitySelected}
			getKey={(choice) => choice.key}
			getLabel={(choice) => choice.label}
			onselect={(choice) => (entity = choice.value)}
			ariaLabel="Filter by entity"
		/>
	</FilterBlock>
	<FilterBlock label="from" active={from !== ""} onreset={() => (from = "")}>
		<label class="date-field">
			<span>From</span>
			<TextInput class="date-input" type="date" bind:value={from} />
		</label>
	</FilterBlock>
	<FilterBlock label="to" active={to !== ""} onreset={() => (to = "")}>
		<label class="date-field">
			<span>To</span>
			<TextInput class="date-input" type="date" bind:value={to} />
		</label>
	</FilterBlock>
	<Button variant="ghost" data-role="clear-filters" onclick={clear}>
		{#snippet icon()}
			<X />
		{/snippet}
		Clear
	</Button>
</div>

<style>
	.filters {
		flex: none;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--ui-space-3);
		padding: 0 var(--app-edge-pad) var(--ui-space-4);
	}

	.date-field {
		display: inline-flex;
		align-items: center;
		gap: var(--ui-space-2);
		color: var(--ui-fg-secondary);
		font-size: var(--ui-fs-sm);
	}

	.date-field :global(.date-input) {
		width: 9.5rem;
	}
</style>
