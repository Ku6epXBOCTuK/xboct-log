import type { Body } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";
import type { TagCount, TagInventoryEntry, TagRecord } from "#lib/api/types.ts";

export type TagsPage = { items: TagCount[]; total: number };

export async function getTags(
	input: Body<"tags_list"> = {},
): Promise<TagsPage> {
	return unwrap(await client.POST(apiPath("tags_list"), { body: input }));
}

export async function getTagDictionary(
	input: Record<string, never> = {},
): Promise<{ items: string[] }> {
	return unwrap(await client.POST(apiPath("tags_dictionary"), { body: input }));
}

export type TagInventoryPage = {
	items: TagInventoryEntry[];
	total: number;
};

export async function listTagInventoryQuery(
	input: Record<string, never> = {},
): Promise<TagInventoryPage> {
	return unwrap(await client.POST(apiPath("tags_inventory"), { body: input }));
}

export async function createTag(input: { name: string }): Promise<TagRecord> {
	return unwrap(await client.POST(apiPath("tags_create"), { body: input }));
}

export async function updateTag(input: {
	name: string;
	patch: { archived: boolean };
}): Promise<TagRecord> {
	return unwrap(await client.POST(apiPath("tags_update"), { body: input }));
}

export async function renameTagCommand(input: {
	name: string;
	new_name: string;
}): Promise<TagRecord> {
	return unwrap(await client.POST(apiPath("tags_rename"), { body: input }));
}
