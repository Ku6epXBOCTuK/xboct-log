import type { Body } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";
import { requireChanges } from "#lib/api/system/guards.ts";

type ActivitySearch = Body<"activity_list">;

export type ActivityOp = NonNullable<ActivitySearch["op"]>;
export type ActivityEntityFilter = NonNullable<ActivitySearch["entity"]>;

export async function getTaskHistory(input: Body<"tasks_history">) {
	const page = unwrap(
		await client.POST(apiPath("tasks_history"), { body: input }),
	);
	return {
		...page,
		items: page.items.map((item) => ({
			...item,
			changes: requireChanges(item.changes, "tasks_history"),
		})),
	};
}

export async function listActivityLog(input: ActivitySearch = {}) {
	const page = unwrap(
		await client.POST(apiPath("activity_list"), { body: input }),
	);
	return {
		...page,
		items: page.items.map((item) => ({
			...item,
			changes: requireChanges(item.changes, "activity_list"),
		})),
	};
}
