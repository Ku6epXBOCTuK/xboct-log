import type { Body } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export async function getTaskRevisions(input: Body<"tasks_revisions_list">) {
	return unwrap(
		await client.POST(apiPath("tasks_revisions_list"), { body: input }),
	);
}
