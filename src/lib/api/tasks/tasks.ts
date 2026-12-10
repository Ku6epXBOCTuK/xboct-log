import type { Body, Reply } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";
import { requireTasks } from "#lib/api/system/guards.ts";
import type { NewTask, TasksByIds } from "#lib/api/types.ts";
import type { Task } from "#lib/types.ts";

type TasksListBody = Body<"tasks_list">;

export type TaskQueryInput = Omit<TasksListBody, "offset" | "fields"> & {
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

type TaskListPage = Omit<Reply<"tasks_list">, "items"> & { items: unknown[] };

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

export async function getTasksByIds(
	input: Body<"tasks_get_many">,
): Promise<TasksByIds> {
	return unwrap(await client.POST(apiPath("tasks_get_many"), { body: input }));
}

export type TaskRef = Reply<"tasks_get">;

export async function getTask(input: Body<"tasks_get">): Promise<TaskRef> {
	return unwrap(await client.POST(apiPath("tasks_get"), { body: input }));
}

export type TaskCreated = Reply<"tasks_create">;

export async function createTask(input: NewTask): Promise<TaskCreated> {
	return unwrap(await client.POST(apiPath("tasks_create"), { body: input }));
}

export type CreateBatch = Reply<"tasks_create_many">;

export async function createTasks(
	input: Body<"tasks_create_many">,
): Promise<CreateBatch> {
	return unwrap(
		await client.POST(apiPath("tasks_create_many"), { body: input }),
	);
}

export type TaskUpdated = Reply<"tasks_update">;

export async function updateTask(
	input: Body<"tasks_update">,
): Promise<TaskUpdated> {
	const { patch, ...rest } = input;
	return unwrap(
		await client.POST(apiPath("tasks_update"), {
			body: { ...rest, ...(patch ?? {}) },
		}),
	);
}

export type UpdateBatch = Reply<"tasks_update_many">;

export async function updateTasks(
	input: Body<"tasks_update_many">,
): Promise<UpdateBatch> {
	return unwrap(
		await client.POST(apiPath("tasks_update_many"), {
			body: {
				items: input.items.map(({ patch, ...rest }) => ({
					...rest,
					...(patch ?? {}),
				})),
			},
		}),
	);
}

export type TaskClosed = Reply<"tasks_close">;

export async function closeTask(
	input: Body<"tasks_close">,
): Promise<TaskClosed> {
	return unwrap(await client.POST(apiPath("tasks_close"), { body: input }));
}

export type CloseBatch = Reply<"tasks_close_many">;

export async function closeTasks(
	input: Body<"tasks_close_many">,
): Promise<CloseBatch> {
	return unwrap(
		await client.POST(apiPath("tasks_close_many"), { body: input }),
	);
}

export async function deleteTask(
	input: Body<"tasks_delete">,
): Promise<Reply<"tasks_delete">> {
	return unwrap(await client.POST(apiPath("tasks_delete"), { body: input }));
}

export async function restoreTask(input: Body<"tasks_restore">) {
	return unwrap(await client.POST(apiPath("tasks_restore"), { body: input }));
}

export async function moveTask(input: Body<"tasks_move">) {
	return unwrap(await client.POST(apiPath("tasks_move"), { body: input }));
}
