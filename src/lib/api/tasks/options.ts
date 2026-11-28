import { apiPath, client, unwrap } from "#lib/api/system/client.ts";
import { requireTasks } from "#lib/api/system/guards.ts";
import type { Task } from "#lib/types.ts";

export type TaskOptionsPage = { items: Task[]; total: number };

export async function getTaskOptions(
	input: { project_id?: string; q?: string; limit?: number } = {},
): Promise<TaskOptionsPage> {
	const page = unwrap(
		await client.POST(apiPath("tasks_options"), { body: input }),
	);
	return { ...page, items: requireTasks(page.items, "tasks_options") };
}
