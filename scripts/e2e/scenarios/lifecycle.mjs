import assert from "node:assert/strict";
import { failed, idOf, items, ok } from "../lib/suite.mjs";

export const title = "cleanup and deletion";

export async function run({ client, data, check }) {
	const { e2eId, auxId, blocked, root, batchA, batchB } = data;

	await check("scopes_update", async () => {
		const list = ok(
			await client.callTool("scopes_list", { project_id: e2eId }),
			"scopes_list",
		);
		const scope = items(list, "scopes_list").find(
			(item) => item.name === "backend",
		);
		const updated = ok(
			await client.callTool("scopes_update", {
				scope_id: scope.id,
				patch: { name: "api" },
			}),
			"scopes_update",
		);
		assert.equal(updated.name, "api");
	});
	await check("scopes_delete dry_run", async () => {
		const list = ok(
			await client.callTool("scopes_list", { project_id: e2eId }),
			"scopes_list",
		);
		const scope = items(list, "scopes_list").find(
			(item) => item.name === "api",
		);
		const report = ok(
			await client.callTool("scopes_delete", {
				scope_id: scope.id,
				dry_run: true,
			}),
			"scopes_delete",
		);
		assert.equal(report.dry_run, true);
		assert.ok(Array.isArray(report.task_ids));
	});
	await check("projects_update", async () => {
		const project = ok(
			await client.callTool("projects_update", {
				project_id: e2eId,
				patch: { name: "E2E renamed" },
			}),
			"projects_update",
		);
		assert.equal(project.name, "E2E renamed");
		assert.equal(project.slug, "e2e-renamed");
	});
	await check("webhook token lifecycle", async () => {
		ok(
			await client.callTool("projects_update", {
				project_id: e2eId,
				patch: { repo: "github.com/acme/e2e" },
			}),
			"projects_update repo",
		);
		const created = ok(
			await client.callTool("webhook_tokens_create", {
				project_id: e2eId,
				name: "e2e-hook",
			}),
			"webhook_tokens_create",
		);
		assert.match(created.token, /^xbl_hook_[0-9a-f]{64}$/);
		assert.equal(created.project_id, e2eId);
		assert.equal(created.revoked_at ?? null, null);
		const listed = ok(
			await client.callTool("webhook_tokens_list", { project_id: e2eId }),
			"webhook_tokens_list",
		);
		const tokens = items(listed, "webhook_tokens_list");
		assert.equal(tokens.length, 1);
		assert.equal(tokens[0].id, created.id);
		assert.ok(!("token" in tokens[0]));
		assert.ok(!JSON.stringify(listed).includes(created.token));
		const revoked = ok(
			await client.callTool("webhook_tokens_revoke", {
				token_id: created.id,
			}),
			"webhook_tokens_revoke",
		);
		assert.ok(revoked.revoked_at);
		const history = ok(
			await client.callTool("webhook_tokens_list", { project_id: e2eId }),
			"webhook_tokens_list history",
		);
		assert.ok(
			items(history, "webhook_tokens_list").some(
				(item) => item.id === created.id && item.revoked_at,
			),
		);
	});

	await check("projects_create generates a stable id", async () => {
		const project = ok(
			await client.callTool("projects_create", {
				name: "Generated E2E Project",
				prefix: "GEN",
			}),
			"projects_create generated",
		);
		assert.equal(project.slug, "generated-e2e-project");
		assert.equal(project.id.length, 8);
		assert.ok(!("key" in project));
		const renamed = ok(
			await client.callTool("projects_update", {
				project_id: project.id,
				patch: { name: "MVP" },
			}),
			"projects_update generated",
		);
		assert.equal(renamed.id, project.id);
		assert.equal(renamed.slug, "mvp");
		const task = ok(
			await client.callTool("tasks_create", {
				project_id: project.id,
				title: "Generated project task",
			}),
			"tasks_create generated",
		);
		assert.equal(task.id, "GEN-1");
		const archived = ok(
			await client.callTool("projects_update", {
				project_id: project.id,
				patch: { archived: true },
			}),
			"projects_update archive",
		);
		assert.equal(archived.prefix, "GEN-ARCH1");
		assert.equal(archived.slug, "mvp-arch1");
		const rekeyed = ok(
			await client.callTool("tasks_get", { task_id: "GEN-ARCH1-1" }),
			"tasks_get rekeyed",
		);
		assert.equal(rekeyed.id, "GEN-ARCH1-1");
		failed(
			await client.callTool("tasks_get", { task_id: "GEN-1" }),
			"stale prefix does not resolve",
		);
	});

	await check("tasks_close", async () => {
		const result = ok(
			await client.callTool("tasks_close", {
				task_id: idOf(blocked),
				reason: "fixed",
			}),
			"tasks_close",
		);
		const task = result.item ?? result;
		assert.equal(task.status, "done");
	});
	await check("tasks_close_many", async () => {
		ok(
			await client.callTool("tasks_close_many", {
				items: [{ task_id: idOf(batchB), reason: "wontfix" }],
			}),
			"tasks_close_many",
		);
	});
	await check("tasks_list hides closed items only in plans", async () => {
		const closed = idOf(blocked);
		const open = idOf(root);
		const filterPlan = ok(
			await client.callTool("plans_create", { name: "E2E closed filter" }),
			"plans_create closed filter",
		);
		ok(
			await client.callTool("plans_items_add", {
				plan_id: filterPlan.id,
				task_ids: [closed, open],
			}),
			"add plan items in one batch",
		);
		const planned = ok(
			await client.callTool("plans_items_list", {
				plan_id: filterPlan.id,
			}),
			"plans_items_list default",
		);
		assert.deepEqual(
			planned.items.map((item) => item.id),
			[open],
		);
		const plannedAll = ok(
			await client.callTool("plans_items_list", {
				plan_id: filterPlan.id,
				unfinished: false,
			}),
			"plans_items_list all",
		);
		assert.deepEqual(
			plannedAll.items.map((item) => item.id),
			[closed, open],
		);
		const other = ok(
			await client.callTool("tasks_list", { project_id: e2eId }),
			"tasks_list other queries",
		);
		assert.ok(other.items.some((item) => item.id === closed));
	});
	await check("tasks_delete", async () => {
		ok(
			await client.callTool("tasks_delete", { task_id: idOf(batchA) }),
			"tasks_delete",
		);
	});
	await check("tasks_deleted_list", async () => {
		const result = ok(
			await client.callTool("tasks_deleted_list", { project_id: auxId }),
			"tasks_deleted_list",
		);
		assert.ok(
			items(result, "tasks_deleted_list").some(
				(item) => item.id === idOf(batchA),
			),
		);
	});
	await check("tasks_restore", async () => {
		const restored = ok(
			await client.callTool("tasks_restore", { task_id: idOf(batchA) }),
			"tasks_restore",
		);
		const task = restored.item ?? restored;
		assert.equal(task.deleted_at ?? null, null);
	});
}
