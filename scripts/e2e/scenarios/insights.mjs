import assert from "node:assert/strict";
import { idOf, items, ok } from "../lib/suite.mjs";

export const title = "comments, history, activity, stats";

export async function run({ client, data, check }) {
	const { e2eId, root } = data;

	await check("tasks_comments_add, list, edit and delete", async () => {
		const added = ok(
			await client.callTool("tasks_comments_add", {
				task_id: idOf(root),
				body: "first **comment**",
			}),
			"tasks_comments_add",
		);
		const list = ok(
			await client.callTool("tasks_comments_list", { task_id: idOf(root) }),
			"tasks_comments_list",
		);
		assert.ok(
			items(list, "tasks_comments_list").some((item) => item.id === added.id),
		);
		const edited = ok(
			await client.callTool("tasks_comments_edit", {
				comment_id: added.id,
				body: "edited comment",
			}),
			"tasks_comments_edit",
		);
		assert.equal(edited.body, "edited comment");
		ok(
			await client.callTool("tasks_comments_delete", { comment_id: added.id }),
			"tasks_comments_delete",
		);
		const after = ok(
			await client.callTool("tasks_comments_list", { task_id: idOf(root) }),
			"tasks_comments_list after delete",
		);
		assert.equal(
			items(after, "tasks_comments_list").some((item) => item.id === added.id),
			false,
		);
	});
	await check("tasks_revisions_list", async () => {
		ok(
			await client.callTool("tasks_update", {
				task_id: idOf(root),
				description: "second description",
			}),
			"tasks_update description",
		);
		const revisions = ok(
			await client.callTool("tasks_revisions_list", {
				task_id: idOf(root),
				field: "description",
			}),
			"tasks_revisions_list",
		);
		assert.ok(items(revisions, "tasks_revisions_list").length >= 1);
	});
	await check("tasks_history", async () => {
		const history = ok(
			await client.callTool("tasks_history", { task_id: idOf(root) }),
			"tasks_history",
		);
		assert.ok(items(history, "tasks_history").length >= 1);
	});
	await check("activity_list", async () => {
		const activity = ok(
			await client.callTool("activity_list", { entity: "task", limit: 50 }),
			"activity_list",
		);
		assert.ok(items(activity, "activity_list").length >= 1);
		assert.ok(activity.ops.length >= 1);
	});
	await check("request_log_list", async () => {
		const log = ok(
			await client.callTool("request_log_list", {
				op: "tasks_list",
				limit: 50,
			}),
			"request_log_list",
		);
		assert.ok(log.total >= 1);
		assert.ok(log.items.some((item) => item.op === "tasks_list"));

		const created = ok(
			await client.callTool("request_log_list", {
				op: "tasks_create",
				limit: 50,
			}),
			"request_log_list values",
		);
		const rootCall = created.items.find(
			(item) => item.params?.title === "Root task",
		);
		assert.ok(rootCall, "the create call is absent from the log");
		assert.equal(rootCall.source, "mcp");
		assert.ok(typeof rootCall.instance_id === "string");
		assert.equal(rootCall.params.description, "first description");
		assert.deepEqual(rootCall.params.tags, ["e2e-renamed"]);

		const errors = ok(
			await client.callTool("request_log_list", {
				op: "tasks_create_many",
				status: "error",
				limit: 50,
			}),
			"request_log_list error text",
		);
		assert.ok(
			errors.items.some((item) => /project_id/.test(item.error_message ?? "")),
			"the error text is absent from the log",
		);
	});
	await check("request_log_export", async () => {
		const exported = ok(
			await client.callTool("request_log_export", { limit: 100 }),
			"request_log_export",
		);
		assert.ok(exported.count >= 1);
		assert.equal(exported.content.trim().split("\n").length, exported.count);
		for (const line of exported.content.trim().split("\n")) {
			const item = JSON.parse(line);
			assert.equal(item.source, "mcp");
			assert.ok(typeof item.instance_id === "string");
		}
	});
	await check("data_shape", async () => {
		const shape = ok(await client.callTool("data_shape", {}), "data_shape");
		const text = JSON.stringify(shape);
		assert.equal(shape.version, 1);
		assert.ok(shape.min_group >= 2);
		assert.ok(!text.includes("Root task"));
		assert.ok(!text.includes(e2eId));
		assert.ok(
			shape.facts.some(
				(fact) =>
					fact.kind === "rows" && fact.table === "tasks" && fact.count > 0,
			),
		);
		assert.ok(
			shape.facts.some(
				(fact) =>
					fact.kind === "domain" &&
					fact.table === "tasks" &&
					fact.column === "status" &&
					fact.values.includes("backlog"),
			),
		);
		for (const fact of shape.facts) {
			if (["length", "nulls", "value"].includes(fact.kind)) {
				assert.ok(fact.count >= shape.min_group);
			}
		}
	});
	await check("tasks_stats", async () => {
		const stats = ok(await client.callTool("tasks_stats", {}), "tasks_stats");
		assert.deepEqual(Object.keys(stats.tasks).sort(), [
			"backlog",
			"blocked",
			"cancelled",
			"done",
			"in-progress",
			"open",
		]);
	});
}
