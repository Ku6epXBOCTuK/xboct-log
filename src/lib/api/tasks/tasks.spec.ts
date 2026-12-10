import { beforeEach, describe, expect, it, vi } from "vitest";
import { apiPath } from "#lib/api/system/client.ts";
import { getTasks, updateTask } from "#lib/api/tasks/tasks.ts";

const { post, reply } = vi.hoisted(() => ({
	post: vi.fn(),
	reply: {
		value: { items: [], total: 0, offset: 0, size: 0, page_size: 50 } as {
			items: unknown[];
			total: number;
			offset: number;
			size: number;
			page_size: number;
		},
	},
}));

vi.mock("#lib/api/system/client.ts", () => ({
	client: {
		POST: (path: string, options: unknown) => {
			post(path, options);
			return { data: reply.value };
		},
	},
	unwrap: (answer: { data?: unknown }) => answer.data,
	apiPath: (op: string) => `/api/${op}`,
	ApiError: class ApiError extends Error {
		constructor(_status: number, _kind: string, message: string) {
			super(message);
		}
	},
}));

beforeEach(() => {
	post.mockReset();
	reply.value = { items: [], total: 0, offset: 0, size: 0, page_size: 50 };
});

function bodyOf(call: number): Record<string, unknown> {
	const options = post.mock.calls[call]?.[1] as {
		body: Record<string, unknown>;
	};
	return options.body;
}

describe("task list requests", () => {
	it("turns a page into documented offset and limit", async () => {
		await getTasks({ page: 3, project_id: "log" });

		expect(post).toHaveBeenCalledWith(apiPath("tasks_list"), {
			body: expect.objectContaining({
				project_id: "log",
				offset: 100,
				limit: 50,
			}),
		});
		expect(bodyOf(0)).not.toHaveProperty("page");
		expect(bodyOf(0)).not.toHaveProperty("fields");
	});

	it("keeps an unpaged request untouched", async () => {
		await getTasks({ limit: 1000 });

		expect(bodyOf(0)).toEqual({ limit: 1000 });
	});

	it("asks for a sorted deleted page through tasks_list", async () => {
		await getTasks({
			page: 2,
			project_id: "log",
			q: "gone",
			deleted_only: true,
			sort: "number",
			order: "desc",
		});

		expect(bodyOf(0)).toEqual({
			project_id: "log",
			q: "gone",
			deleted_only: true,
			sort: "number",
			order: "desc",
			offset: 50,
			limit: 50,
		});
	});

	it("rejects an invalid page before a request is made", async () => {
		await expect(getTasks({ page: 0 })).rejects.toThrow("positive integer");
		expect(post).not.toHaveBeenCalled();
	});

	it("accepts a full task from the list contract", async () => {
		reply.value.items = [
			{
				id: "LOG-1",
				project_id: "log",
				number: 1,
				plan_ids: [],
				blocked_by: [],
			},
		];

		const page = await getTasks({});

		expect(page.items).toHaveLength(1);
	});

	it("rejects a projected item instead of casting it to a task", async () => {
		reply.value.items = [{ id: "LOG-1", project_id: "log", number: 1 }];

		await expect(getTasks({})).rejects.toThrow("returned a projected task");
	});
});

describe("task updates", () => {
	it("sends patch fields flat", async () => {
		reply.value = {
			items: [],
			total: 0,
			offset: 0,
			size: 0,
			page_size: 50,
		};

		await updateTask({ task_id: "LOG-42", patch: { status: "done" } });

		expect(post).toHaveBeenCalledWith(apiPath("tasks_update"), {
			body: { task_id: "LOG-42", status: "done" },
		});
		expect(bodyOf(0)).not.toHaveProperty("patch");
	});
});
