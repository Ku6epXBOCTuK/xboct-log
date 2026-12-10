import type { AssigneeRecord } from "#lib/api/types.ts";
import {
	createAssignee,
	deleteAssignee,
	getAssignees,
	renameAssignee,
} from "#lib/api/workspace/assignees.ts";
import type { DataLayer } from "#lib/data/data.svelte.ts";

export function createAssigneeStore(
	data: DataLayer,
	initial: AssigneeRecord[] = [],
) {
	const entries = data.cell<AssigneeRecord[]>("assignees:entries", initial);
	let loaded = $state(false);

	async function load(force = false) {
		await data.load(
			"assignees",
			async () => getAssignees({}),
			(page) => {
				entries.set(page.items);
				loaded = true;
			},
			force,
		);
	}

	async function refreshTasks() {
		data.touch("tasks");
		await load(true);
	}

	return {
		get all() {
			return entries.value;
		},
		get loaded() {
			return loaded;
		},
		load,
		async refresh() {
			await load(true);
		},
		async create(name: string) {
			await createAssignee({ name });
			await refreshTasks();
		},
		async rename(name: string, newName: string) {
			await renameAssignee({ name, new_name: newName });
			await refreshTasks();
		},
		async remove(name: string) {
			await deleteAssignee({ name });
			await refreshTasks();
		},
	};
}

export type AssigneeStore = ReturnType<typeof createAssigneeStore>;
