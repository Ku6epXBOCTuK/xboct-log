import type { Body } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export async function getAssignees(input: Body<"assignees_list"> = {}) {
	return unwrap(await client.POST(apiPath("assignees_list"), { body: input }));
}

export async function createAssignee(input: Body<"assignees_create">) {
	return unwrap(
		await client.POST(apiPath("assignees_create"), { body: input }),
	);
}

export async function renameAssignee(input: Body<"assignees_rename">) {
	return unwrap(
		await client.POST(apiPath("assignees_rename"), { body: input }),
	);
}

export async function deleteAssignee(input: Body<"assignees_delete">) {
	return unwrap(
		await client.POST(apiPath("assignees_delete"), { body: input }),
	);
}
