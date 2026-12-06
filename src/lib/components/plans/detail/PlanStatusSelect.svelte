<script lang="ts">
	import Select from "@ku6epxboctuk/ui-kit/components/Select.svelte";
	import { createSelect } from "@ku6epxboctuk/ui-kit/headless/select.svelte.ts";
	import type { PlanStatus } from "#lib/api/plans/plans.ts";
	import StatusDot from "#lib/components/ui/StatusDot.svelte";
	import ChevronDown from "~icons/lucide/chevron-down";

	interface Props {
		value: PlanStatus;
		version: string;
		saving?: boolean;
		onchange: (status: PlanStatus, version: string) => void;
	}

	let { value, version, saving = false, onchange }: Props = $props();
	let openedVersion = $state("");

	const options: { value: PlanStatus; label: string }[] = [
		{ value: "backlog", label: "Backlog" },
		{ value: "active", label: "Active" },
		{ value: "done", label: "Done" },
		{ value: "cancelled", label: "Cancelled" },
	];

	const select = createSelect<(typeof options)[number]>({
		items: () => options,
		getLabel: (option) => option.label,
		onOpen: () => {
			openedVersion = version;
		},
		onPick: (option) => onchange(option.value, openedVersion),
	});

	const labelOf = (status: PlanStatus) =>
		options.find((option) => option.value === status)?.label ?? status;
</script>

{#snippet trigger()}
	<button
		type="button"
		data-part="trigger"
		aria-haspopup="listbox"
		aria-expanded={select.open}
		aria-label="Plan status"
		disabled={saving}
		onclick={() => select.toggle()}
	>
		<StatusDot status={value} size="sm" />
		<span data-part="trigger-label">{labelOf(value)}</span>
		<span data-part="trigger-caret">
			<ChevronDown />
		</span>
	</button>
{/snippet}

{#snippet option(item: (typeof options)[number])}
	<StatusDot status={item.value} size="sm" />
	<span data-part="option-label">{item.label}</span>
{/snippet}

<Select
	{select}
	getKey={(item) => item.value}
	{trigger}
	{option}
	isSelected={(item) => item.value === value}
	size="sm"
	variant="filter"
	listLabel="Plan status"
/>
