import type { Body, Reply } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";
import { requireTasks } from "#lib/api/system/guards.ts";
import type { NewTask, TaskPatch, TasksByIds } from "#lib/api/types.ts";
import type { ClosedReason, Task } from "#lib/types.ts";

type TasksListBody = Body<"tasks_list">;
type DeletedListBody = Body<"tasks_deleted_list">;

export type TaskQueryInput = Omit<TasksListBody, "offset" | "fields"> & {
	page?: number;
};
export type DeletedTaskQueryInput = Omit<
	DeletedListBody,
	"offset" | "fields"
> & {
	page?: number;
};

export type TaskPage = Omit<Reply<"tasks_list">, "items"> & { items: Task[] };

const UI_PAGE_SIZE = 50;

function pagePaging(page: number) {
	if (!Number.isSafeInteger(page) || page < 1) {
		throw new RangeError("page must be a positive integer");
	}
	return {
		limit: UI_PAGE_SIZE,
		offset: (page - 1) * UI_PAGE_SIZE,
	};
}

type TaskListPage = {
	items: unknown[];
	total: number;
	offset: number;
	size: number;
	page_size: number;
	next_offset?: number | null;
};

function requireTaskPage<P extends TaskListPage>(
	page: P,
	op: string,
): TaskPage {
	return { ...page, items: requireTasks(page.items, op) };
}

export async function getTasks(input: TaskQueryInput): Promise<TaskPage> {
	const { page, limit, ...filters } = input;
	const paging =
		page === undefined ? { limit: limit ?? 100 } : pagePaging(page);
	const body: TasksListBody = { ...filters, ...paging };
	return requireTaskPage(
		unwrap(await client.POST(apiPath("tasks_list"), { body })),
		"tasks_list",
	);
}

export async function listDeletedTasks(
	input: DeletedTaskQueryInput,
): Promise<TaskPage> {
	const { page, limit, ...filters } = input;
	const paging = page === undefined ? { limit: limit ?? 50 } : pagePaging(page);
	const body: DeletedListBody = { ...filters, ...paging };
	return requireTaskPage(
		unwrap(await client.POST(apiPath("tasks_deleted_list"), { body })),
		"tasks_deleted_list",
	);
}

export async function getTasksByIds(input: {
	task_ids: string[];
}): Promise<TasksByIds> {
	return unwrap(await client.POST(apiPath("tasks_get_many"), { body: input }));
}

export type TaskRef = Reply<"tasks_get">;

export async function getTask(input: { task_id: string }): Promise<TaskRef> {
	return unwrap(await client.POST(apiPath("tasks_get"), { body: input }));
}

export type TaskCreated = Reply<"tasks_create">;

export async function createTask(input: NewTask): Promise<TaskCreated> {
	return unwrap(await client.POST(apiPath("tasks_create"), { body: input }));
}

export type CreateBatch = Reply<"tasks_create_many">;

export async function createTasks(input: {
	items: NewTask[];
}): Promise<CreateBatch> {
	return unwrap(
		await client.POST(apiPath("tasks_create_many"), { body: input }),
	);
}

export type TaskUpdated = Reply<"tasks_update">;

export async function updateTask(input: {
	task_id: string;
	patch?: TaskPatch;
}): Promise<TaskUpdated> {
	const { task_id, patch } = input;
	return unwrap(
		await client.POST(apiPath("tasks_update"), {
			body: { task_id, ...(patch ?? {}) },
		}),
	);
}

export type UpdateBatch = Reply<"tasks_update_many">;

export async function updateTasks(input: {
	items: { task_id: string; patch: TaskPatch }[];
}): Promise<UpdateBatch> {
	return unwrap(
		await client.POST(apiPath("tasks_update_many"), {
			body: {
				items: input.items.map(({ task_id, patch }) => ({
					task_id,
					...patch,
				})),
			},
		}),
	);
}

export type TaskClosed = Reply<"tasks_close">;

export async function closeTask(input: {
	task_id: string;
	reason: ClosedReason;
}): Promise<TaskClosed> {
	return unwrap(await client.POST(apiPath("tasks_close"), { body: input }));
}

export type CloseBatch = Reply<"tasks_close_many">;

export async function closeTasks(input: {
	items: { task_id: string; reason: ClosedReason }[];
}): Promise<CloseBatch> {
	return unwrap(
		await client.POST(apiPath("tasks_close_many"), { body: input }),
	);
}

export async function deleteTask(input: {
	task_id: string;
}): Promise<Reply<"tasks_delete">> {
	return unwrap(await client.POST(apiPath("tasks_delete"), { body: input }));
}

export async function restoreTask(input: { task_id: string }): Promise<Task> {
	return unwrap(await client.POST(apiPath("tasks_restore"), { body: input }));
}

export async function moveTask(input: {
	task_id: string;
	project_id: string;
}): Promise<Task> {
	return unwrap(await client.POST(apiPath("tasks_move"), { body: input }));
}
