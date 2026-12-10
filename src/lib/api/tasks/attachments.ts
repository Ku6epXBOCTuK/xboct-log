import type { Body } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export async function getTaskAttachments(input: Body<"attachments_list">) {
	return unwrap(
		await client.POST(apiPath("attachments_list"), { body: input }),
	);
}

export async function getDeletedAttachments(
	input: Body<"attachments_deleted_list"> = {},
) {
	return unwrap(
		await client.POST(apiPath("attachments_deleted_list"), { body: input }),
	);
}

export async function addTaskAttachment(input: Body<"attachments_add">) {
	return unwrap(await client.POST(apiPath("attachments_add"), { body: input }));
}

export async function removeTaskAttachment(input: Body<"attachments_delete">) {
	return unwrap(
		await client.POST(apiPath("attachments_delete"), { body: input }),
	);
}

export async function restoreTaskAttachment(
	input: Body<"attachments_restore">,
) {
	return unwrap(
		await client.POST(apiPath("attachments_restore"), { body: input }),
	);
}

export async function moveTaskAttachment(input: Body<"attachments_move">) {
	return unwrap(
		await client.POST(apiPath("attachments_move"), { body: input }),
	);
}

export async function copyTaskAttachment(input: Body<"attachments_copy">) {
	return unwrap(
		await client.POST(apiPath("attachments_copy"), { body: input }),
	);
}

export async function purgeTaskAttachment(input: Body<"attachments_purge">) {
	return unwrap(
		await client.POST(apiPath("attachments_purge"), { body: input }),
	);
}

export async function checkTaskAttachments(
	input: Body<"attachments_verify"> = {},
) {
	return unwrap(
		await client.POST(apiPath("attachments_verify"), { body: input }),
	);
}
