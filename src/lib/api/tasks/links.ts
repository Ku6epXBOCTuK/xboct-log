import type { Body } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export type LinkType = Body<"tasks_add_link">["link_type"];

export async function addBlocker(input: Body<"tasks_add_blocker">) {
	return unwrap(
		await client.POST(apiPath("tasks_add_blocker"), { body: input }),
	);
}

export async function removeBlocker(input: Body<"tasks_remove_blocker">) {
	return unwrap(
		await client.POST(apiPath("tasks_remove_blocker"), { body: input }),
	);
}

export async function addLink(input: Body<"tasks_add_link">) {
	return unwrap(await client.POST(apiPath("tasks_add_link"), { body: input }));
}

export async function removeLink(input: Body<"tasks_remove_link">) {
	return unwrap(
		await client.POST(apiPath("tasks_remove_link"), { body: input }),
	);
}
