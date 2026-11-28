import { apiPath, client, unwrap } from "#lib/api/system/client.ts";
import type { TaskRevision } from "#lib/types.ts";

export type RevisionsPage = { items: TaskRevision[]; total: number };

export async function getTaskRevisions(input: {
	task_id: string;
	field?: "description" | "comment";
	limit?: number;
}): Promise<RevisionsPage> {
	return unwrap(
		await client.POST(apiPath("tasks_revisions_list"), { body: input }),
	);
}
