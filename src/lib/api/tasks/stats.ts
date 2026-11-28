import type { Reply } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export type TaskStats = Reply<"tasks_stats">;

export async function getTaskStats(
	input: Record<string, never> = {},
): Promise<TaskStats> {
	return unwrap(await client.POST(apiPath("tasks_stats"), { body: input }));
}
