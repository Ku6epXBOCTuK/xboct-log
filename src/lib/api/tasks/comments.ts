import type { Body } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export async function listComments(input: Body<"tasks_comments_list">) {
	return unwrap(
		await client.POST(apiPath("tasks_comments_list"), { body: input }),
	);
}

export async function addComment(input: Body<"tasks_comments_add">) {
	return unwrap(
		await client.POST(apiPath("tasks_comments_add"), { body: input }),
	);
}

export async function editComment(input: Body<"tasks_comments_edit">) {
	return unwrap(
		await client.POST(apiPath("tasks_comments_edit"), { body: input }),
	);
}

export async function deleteComment(input: Body<"tasks_comments_delete">) {
	return unwrap(
		await client.POST(apiPath("tasks_comments_delete"), { body: input }),
	);
}
