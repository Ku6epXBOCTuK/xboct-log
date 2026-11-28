import type { operations } from "#lib/api/schema.d.ts";
import { client, unwrap } from "#lib/api/system/client.ts";
import type {
	BatchItem,
	CreateBatchItem,
	DeleteTaskOutcome,
	NewTask,
	TaskPatch,
	TasksByIds,
	TaskUpdateOutcome,
} from "#lib/api/types.ts";
import type { ClosedReason, Task } from "#lib/types.ts";

type TasksListBody =
	operations["tasks_list"]["requestBody"]["content"]["application/json"];
type DeletedListBody =
	operations["tasks_deleted_list"]["requestBody"]["content"]["application/json"];

export type TaskQueryInput = Omit<TasksListBody, "offset" | "fields"> & {
	page?: number;
};
export type DeletedTaskQueryInput = Omit<
	DeletedListBody,
	"offset" | "fields"
> & {
	page?: number;
};

export type TaskPage = {
	items: Task[];
	total: number;
	offset: number;
	size: number;
	page_size: number;
	next_offset?: number | null;
};

const UI_PAGE_SIZE = 50;
const UI_FIELDS = [
	"title",
	"status",
	"priority",
	"is_epic",
	"epic_id",
	"scope_id",
	"tags",
	"estimate",
	"due_at",
	"attachments_count",
	"created_at",
	"closed_at",
	"blocked_by",
	"blocked_reason",
	"blocks",
] as const satisfies readonly string[];

function pagePaging(page: number, fields?: readonly string[]) {
	if (!Number.isSafeInteger(page) || page < 1) {
		throw new RangeError("page must be a positive integer");
	}
	return {
		limit: UI_PAGE_SIZE,
		offset: (page - 1) * UI_PAGE_SIZE,
		...(fields === undefined ? {} : { fields: [...fields] }),
	};
}

export async function getTasks(input: TaskQueryInput): Promise<TaskPage> {
	const { page, limit, ...filters } = input;
	const paging =
		page === undefined ? { limit: limit ?? 100 } : pagePaging(page, UI_FIELDS);
	const body: TasksListBody = { ...filters, ...paging };
	return unwrap<TaskPage>(await client.POST("/api/tasks_list", { body }));
}

export async function listDeletedTasks(
	input: DeletedTaskQueryInput,
): Promise<TaskPage> {
	const { page, limit, ...filters } = input;
	const paging = page === undefined ? { limit: limit ?? 50 } : pagePaging(page);
	const body: DeletedListBody = { ...filters, ...paging };
	return unwrap<TaskPage>(
		await client.POST("/api/tasks_deleted_list", { body }),
	);
}

export async function getTasksByIds(input: {
	task_ids: string[];
}): Promise<TasksByIds> {
	return unwrap<TasksByIds>(
		await client.POST("/api/tasks_get_many", { body: input }),
	);
}

export type TaskRef = Task & {
	children_counts?: Record<string, number>;
};

export async function getTask(input: { task_id: string }): Promise<TaskRef> {
	return unwrap<TaskRef>(await client.POST("/api/tasks_get", { body: input }));
}

export type TaskCreated = Task & { warnings: string[] };

export async function createTask(input: NewTask): Promise<TaskCreated> {
	return unwrap<TaskCreated>(
		await client.POST("/api/tasks_create", { body: input as never }),
	);
}

export type CreateBatch = {
	items: CreateBatchItem[];
	succeeded: number;
	failed: number;
};

export async function createTasks(input: {
	items: NewTask[];
}): Promise<CreateBatch> {
	return unwrap<CreateBatch>(
		await client.POST("/api/tasks_create_many", { body: input as never }),
	);
}

export type TaskUpdated = Task & TaskUpdateOutcome & { warnings: string[] };

export async function updateTask(input: {
	task_id: string;
	patch?: TaskPatch;
}): Promise<TaskUpdated> {
	return unwrap<TaskUpdated>(
		await client.POST("/api/tasks_update", { body: input as never }),
	);
}

export type UpdateBatch = {
	items: (BatchItem & { warnings?: string[] })[];
	succeeded: number;
	failed: number;
};

export async function updateTasks(input: {
	items: { task_id: string; patch: TaskPatch }[];
}): Promise<UpdateBatch> {
	return unwrap<UpdateBatch>(
		await client.POST("/api/tasks_update_many", { body: input as never }),
	);
}

export type TaskClosed = Task & {
	changes: TaskUpdateOutcome["changes"];
	released: NonNullable<TaskUpdateOutcome["released"]>;
	warnings: string[];
	closed_epic?: Task;
};

export async function closeTask(input: {
	task_id: string;
	reason: ClosedReason;
}): Promise<TaskClosed> {
	return unwrap<TaskClosed>(
		await client.POST("/api/tasks_close", { body: input }),
	);
}

export async function closeTasks(input: {
	items: { task_id: string; reason: ClosedReason }[];
}): Promise<UpdateBatch> {
	return unwrap<UpdateBatch>(
		await client.POST("/api/tasks_close_many", { body: input }),
	);
}

export async function deleteTask(input: {
	task_id: string;
}): Promise<DeleteTaskOutcome> {
	return unwrap<DeleteTaskOutcome>(
		await client.POST("/api/tasks_delete", { body: input }),
	);
}

export async function restoreTask(input: { task_id: string }): Promise<Task> {
	return unwrap<Task>(await client.POST("/api/tasks_restore", { body: input }));
}

export async function moveTask(input: {
	task_id: string;
	project_id: string;
}): Promise<Task> {
	return unwrap<Task>(await client.POST("/api/tasks_move", { body: input }));
}
