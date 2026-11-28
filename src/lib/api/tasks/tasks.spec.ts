import { beforeEach, describe, expect, it, vi } from "vitest";
import { getTasks, listDeletedTasks } from "#lib/api/tasks/tasks.ts";

const { post } = vi.hoisted(() => ({ post: vi.fn() }));

vi.mock("#lib/api/system/client.ts", () => ({
	client: {
		POST: (path: string, options: unknown) => {
			post(path, options);
			return {
				data: { items: [], total: 0, offset: 0, size: 0, page_size: 50 },
			};
		},
	},
	unwrap: (answer: { data?: unknown }) => answer.data,
}));

beforeEach(() => post.mockReset());

function bodyOf(call: number): Record<string, unknown> {
	const options = post.mock.calls[call]?.[1] as {
		body: Record<string, unknown>;
	};
	return options.body;
}

describe("task list requests", () => {
	it("turns a page into documented offset, limit and fields", async () => {
		await getTasks({ page: 3, project_id: "log" });

		expect(post).toHaveBeenCalledWith("/api/tasks_list", {
			body: expect.objectContaining({
				project_id: "log",
				offset: 100,
				limit: 50,
				fields: expect.arrayContaining(["blocked_reason"]),
			}),
		});
		expect(bodyOf(0)).not.toHaveProperty("page");
	});

	it("keeps an unpaged request untouched", async () => {
		await getTasks({ limit: 1000 });

		expect(bodyOf(0)).toEqual({ limit: 1000 });
	});

	it("asks for a deleted page without a field projection", async () => {
		await listDeletedTasks({ page: 2, project_id: "log", q: "gone" });

		expect(bodyOf(0)).toEqual({
			project_id: "log",
			q: "gone",
			offset: 50,
			limit: 50,
		});
	});

	it("rejects an invalid page before a request is made", async () => {
		await expect(getTasks({ page: 0 })).rejects.toThrow("positive integer");
		expect(post).not.toHaveBeenCalled();
	});
});
