<script lang="ts">
	import Button from "@ku6epxboctuk/ui-kit/components/Button.svelte";
	import TextInput from "@ku6epxboctuk/ui-kit/components/TextInput.svelte";
	import AssigneeManagerDialog from "#lib/components/assignees/AssigneeManagerDialog.svelte";
	import SingleSelect from "#lib/components/ui/select/SingleSelect.svelte";
	import { useBoard } from "#lib/state/board.svelte.ts";
	import { useTaskEditorSlot } from "#lib/state/tasks/task-editor.ts";
	import { toSourceFile, validateTaskDraft } from "#lib/tasks/fields/fields.ts";
	import { normalizeDueDate } from "#lib/tasks/presentation/display.ts";
	import { ESTIMATES, type Estimate } from "#lib/types.ts";

	const slot = useTaskEditorSlot();
	const editor = $derived(slot.current);
	const { assignees } = useBoard();

	let managerOpen = $state(false);

	type AssigneeChoice = { key: string; label: string; tasks: number };

	const assigneeChoices = $derived<AssigneeChoice[]>([
		{ key: "", label: "nobody", tasks: 0 },
		...assignees.all.map((record) => ({
			key: record.name,
			label: record.name,
			tasks: record.tasks,
		})),
	]);

	const assigneeChoice = $derived(
		assigneeChoices.find(
			(choice) => choice.key === (editor.value.assignee ?? ""),
		) ?? assigneeChoices[0],
	);

	const estimateChoices: { key: Estimate | ""; label: string }[] = [
		{ key: "", label: "none" },
		...ESTIMATES.map((estimate) => ({ key: estimate, label: estimate })),
	];

	let estimateChoice = $derived(
		estimateChoices.find(
			(choice) => choice.key === (editor.value.estimate ?? ""),
		) ?? estimateChoices[0],
	);

	function changeSourceFile(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const invalid = validateTaskDraft({
			source_file: input.value,
		});

		if (invalid !== null) {
			editor.onerror(invalid);
			input.value = editor.value.source_file ?? "";
			return;
		}

		editor.onfield({ source_file: toSourceFile(input.value) });
	}

	function changeDueAt(event: Event) {
		const raw = (event.currentTarget as HTMLInputElement).value;
		const dueAt = normalizeDueDate(raw);
		if (raw.trim() !== "" && dueAt === null) {
			editor.onerror("invalid due date");
			return;
		}
		editor.onfield({ due_at: dueAt });
	}
</script>

<div class="detail-grid">
	<label class="field">
		Due
		<TextInput
			type="date"
			value={editor.value.due_at ?? ""}
			onchange={changeDueAt}
		/>
	</label>
	<div class="field">
		Estimate
		<SingleSelect
			items={estimateChoices}
			value={estimateChoice}
			getKey={(choice) => choice.key}
			getLabel={(choice) => choice.label}
			onselect={(choice) =>
				editor.onfield({ estimate: choice.key === "" ? null : choice.key })}
			variant="field"
			ariaLabel="Estimate"
		/>
	</div>
	<div class="field">
		<div class="assignee-head">
			Assignee
			<Button
				type="button"
				data-role="assignee-manage"
				onclick={() => (managerOpen = true)}
			>
				Manage
			</Button>
		</div>
		<SingleSelect
			items={assigneeChoices}
			value={assigneeChoice}
			getKey={(choice) => choice.key}
			getLabel={(choice) => choice.label}
			getMeta={(choice) => (choice.tasks > 0 ? `${choice.tasks}` : "")}
			onselect={(choice) =>
				editor.onfield({ assignee: choice.key === "" ? null : choice.key })}
			variant="field"
			ariaLabel="Assignee"
		/>
	</div>
	<label class="field">
		Source file
		<TextInput
			value={editor.value.source_file ?? ""}
			onchange={changeSourceFile}
		/>
	</label>
</div>

<AssigneeManagerDialog
	open={managerOpen}
	onclose={() => (managerOpen = false)}
/>

<style>
	.assignee-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--ui-space-2);
	}
</style>
