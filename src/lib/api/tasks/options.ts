import type { Body } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";
import { requireTasks } from "#lib/api/system/guards.ts";

export async function getTaskOptions(input: Body<"tasks_options"> = {}) {
	const page = unwrap(
		await client.POST(apiPath("tasks_options"), { body: input }),
	);
	return { ...page, items: requireTasks(page.items, "tasks_options") };
}
