import type { Body } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export async function getTags(input: Body<"tags_list"> = {}) {
	return unwrap(await client.POST(apiPath("tags_list"), { body: input }));
}

export async function getTagDictionary(input: Body<"tags_dictionary"> = {}) {
	return unwrap(await client.POST(apiPath("tags_dictionary"), { body: input }));
}

export async function listTagInventoryQuery(
	input: Body<"tags_inventory"> = {},
) {
	return unwrap(await client.POST(apiPath("tags_inventory"), { body: input }));
}

export async function createTag(input: Body<"tags_create">) {
	return unwrap(await client.POST(apiPath("tags_create"), { body: input }));
}

export async function updateTag(input: Body<"tags_update">) {
	return unwrap(await client.POST(apiPath("tags_update"), { body: input }));
}

export async function renameTagCommand(input: Body<"tags_rename">) {
	return unwrap(await client.POST(apiPath("tags_rename"), { body: input }));
}
