import type { operations } from "#lib/api/schema.d.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";
import { requireChanges } from "#lib/api/system/guards.ts";
import type { ActivityItem, ActivityLogItem } from "#lib/types.ts";

type ActivitySearch =
	operations["activity_list"]["requestBody"]["content"]["application/json"];

export type ActivityOp = NonNullable<ActivitySearch["op"]>;
export type ActivityEntityFilter = NonNullable<ActivitySearch["entity"]>;

export type TaskHistoryPage = { items: ActivityItem[]; total: number };

export async function getTaskHistory(input: {
	task_id: string;
	limit?: number;
}): Promise<TaskHistoryPage> {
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

export type ActivityLogPage = {
	items: ActivityLogItem[];
	total: number;
	ops: string[];
};

export async function listActivityLog(
	input: {
		source?: "ui" | "mcp" | "cli";
		op?: ActivityOp;
		entity?: ActivityEntityFilter;
		project_id?: string;
		from?: string;
		to?: string;
		limit?: number;
		offset?: number;
	} = {},
): Promise<ActivityLogPage> {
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
