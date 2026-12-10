import type { Body, Reply } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export type TaskStats = Reply<"tasks_stats">;

export async function getTaskStats(input: Body<"tasks_stats"> = {}) {
	return unwrap(await client.POST(apiPath("tasks_stats"), { body: input }));
}
