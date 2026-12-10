import { apiPath, client, unwrap } from "#lib/api/system/client.ts";
import type { AssigneeRecord, DeleteAssigneeOutcome } from "#lib/api/types.ts";

export type AssigneesPage = { items: AssigneeRecord[] };

export async function getAssignees(
	input: Record<string, never> = {},
): Promise<AssigneesPage> {
	return unwrap(await client.POST(apiPath("assignees_list"), { body: input }));
}

export async function createAssignee(input: {
	name: string;
}): Promise<AssigneeRecord> {
	return unwrap(
		await client.POST(apiPath("assignees_create"), { body: input }),
	);
}

export async function renameAssignee(input: {
	name: string;
	new_name: string;
}): Promise<AssigneeRecord> {
	return unwrap(
		await client.POST(apiPath("assignees_rename"), { body: input }),
	);
}

export async function deleteAssignee(input: {
	name: string;
}): Promise<DeleteAssigneeOutcome> {
	return unwrap(
		await client.POST(apiPath("assignees_delete"), { body: input }),
	);
}
