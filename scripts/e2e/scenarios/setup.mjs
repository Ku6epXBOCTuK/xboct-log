import assert from "node:assert/strict";
import { failed, items, ok } from "../lib/suite.mjs";

export const title = "setup";

export async function run({ client, tools, data, check }) {
	await check("tools/list exposes every registered tool", () => {
		const names = new Set(tools.map((tool) => tool.name));
		for (const name of [
			"data_shape",
			"tasks_create",
			"attachments_read",
			"backup_create",
			"scopes_delete",
			"plans_create",
			"plans_reorder",
			"plans_notes_restore",
			"plans_notes_deleted_list",
			"plans_notes_revisions_list",
			"documents_create",
			"plans_documents_link",
		]) {
			assert.ok(names.has(name), `${name} is missing`);
		}
		for (const name of [
			"plans_list",
			"documents_list",
			"tasks_get",
			"tasks_create",
		]) {
			assert.ok(names.has(name), `${name} is missing`);
		}
	});

	await check("full tool documentation is available on demand", async () => {
		const docs = async (name) => {
			const result = ok(
				await client.callTool("xboct_log_tool_description", { query: name }),
				"xboct_log_tool_description",
			);
			const entry = items(result, name).find((item) => item.name === name);
			assert.ok(entry, `${name} documentation is missing`);
			assert.ok(entry.summary, `${name} has no summary`);
			return entry.body;
		};
		const plansList = await docs("plans_list");
		assert.match(plansList, /tasks_list/);
		assert.doesNotMatch(plansList, /plans_get for one plan's items/);
		assert.match(plansList, /include_deleted/);
		assert.match(plansList, /deleted_only/);
		const documentsList = await docs("documents_list");
		for (const field of [
			"short_body",
			"include_body",
			"total",
			"kind",
			"status",
			"q",
			"sort",
			"deleted_only",
		]) {
			assert.match(documentsList, new RegExp(field));
		}
		for (const name of ["tasks_get", "tasks_create"]) {
			assert.match(await docs(name), /plan_names/);
		}
	});

	await check(
		"plan and pagination rules are in tool documentation",
		async () => {
			const docs = async (name) => {
				const result = ok(
					await client.callTool("xboct_log_tool_description", { query: name }),
					name,
				);
				const entry = items(result, name).find((item) => item.name === name);
				assert.ok(entry, `${name} documentation is missing`);
				return entry.body;
			};
			for (const name of [
				"plans_items_add",
				"plans_items_list",
				"plans_items_remove",
				"plans_get",
				"plans_reorder",
			]) {
				const body = await docs(name);
				assert.match(body, /A plan stores the tasks you add as roots/);
				assert.match(body, /epic children and blockers/);
			}
			for (const name of [
				"tasks_list",
				"tasks_deleted_list",
				"tasks_options",
				"plans_items_list",
			]) {
				const body = await docs(name);
				assert.match(body, /next_offset is offset \+ size/);
				assert.match(body, /24 KB/);
			}
		},
	);

	await check("projects_create", async () => {
		const project = ok(
			await client.callTool("projects_create", {
				name: "E2E",
				prefix: "E2E",
			}),
			"projects_create",
		);
		data.e2eId = project.id;
		assert.equal(data.e2eId.length, 8);
	});
	await check("projects_create the second project", async () => {
		const project = ok(
			await client.callTool("projects_create", {
				name: "Aux",
				prefix: "AUX",
			}),
			"projects_create aux",
		);
		data.auxId = project.id;
	});
	await check("tags_create", async () => {
		const tag = ok(
			await client.callTool("tags_create", { name: "e2e-tag" }),
			"tags_create",
		);
		assert.equal(tag.name, "e2e-tag");
	});
	await check("tags_update", async () => {
		const tag = ok(
			await client.callTool("tags_update", {
				name: "e2e-tag",
				patch: { archived: false },
			}),
			"tags_update",
		);
		assert.equal(tag.archived, false);
	});
	await check("tags_rename", async () => {
		const tag = ok(
			await client.callTool("tags_rename", {
				name: "e2e-tag",
				new_name: "e2e-renamed",
			}),
			"tags_rename",
		);
		assert.equal(tag.name, "e2e-renamed");
	});
	await check("scopes_create", async () => {
		const scope = ok(
			await client.callTool("scopes_create", {
				project_id: data.e2eId,
				name: "backend",
			}),
			"scopes_create",
		);
		assert.equal(scope.name, "backend");
	});

	await check("assignees_create, list, rename and delete", async () => {
		for (const name of ["me", "you"]) {
			const assignee = ok(
				await client.callTool("assignees_create", { name }),
				"assignees_create",
			);
			assert.equal(assignee.name, name);
		}
		const listed = ok(
			await client.callTool("assignees_list", {}),
			"assignees_list",
		);
		assert.ok(listed.items.some((item) => item.name === "me"));
		const temporary = ok(
			await client.callTool("assignees_create", { name: "temp" }),
			"assignees_create temp",
		);
		assert.equal(temporary.name, "temp");
		const renamed = ok(
			await client.callTool("assignees_rename", {
				name: "temp",
				new_name: "temp-2",
			}),
			"assignees_rename",
		);
		assert.equal(renamed.name, "temp-2");
		ok(
			await client.callTool("assignees_delete", { name: "temp-2" }),
			"assignees_delete",
		);
	});

	let root;
	let child;
	let blocked;
	let batchA;
	let batchB;
	await check("tasks_create", async () => {
		root = ok(
			await client.callTool("tasks_create", {
				project_id: data.e2eId,
				title: "Root task",
				description: "first description",
				priority: "high",
				scope: "backend",
				tags: ["e2e-renamed"],
				estimate: "M",
				assignee: "me",
				code_path: "crates/core/src/tasks/model.rs",
				code_symbol: "TaskField::as_str",
			}),
			"tasks_create root",
		);
		assert.equal(root.title, "Root task");
		assert.equal(root.project_id, data.e2eId);
		assert.equal(root.code_path, "crates/core/src/tasks/model.rs");
		assert.equal(root.code_symbol, "TaskField::as_str");
	});
	await check("tasks_create a child and an epic", async () => {
		child = ok(
			await client.callTool("tasks_create", {
				project_id: data.e2eId,
				title: "Child task",
				estimate: "S",
			}),
			"tasks_create child",
		);
		const epic = ok(
			await client.callTool("tasks_create", {
				project_id: data.e2eId,
				title: "Epic task",
				is_epic: true,
			}),
			"tasks_create epic",
		);
		assert.equal(epic.is_epic, true);
	});
	await check("tasks_create a blocked task", async () => {
		blocked = ok(
			await client.callTool("tasks_create", {
				project_id: data.e2eId,
				title: "Blocked task",
				status: "blocked",
				blocked_reason: "waiting",
			}),
			"tasks_create blocked",
		);
		assert.equal(blocked.status, "blocked");
	});
	await check("tasks_create_many", async () => {
		const batch = ok(
			await client.callTool("tasks_create_many", {
				items: [
					{ project_id: data.e2eId, title: "Batch A" },
					{ project_id: data.e2eId, title: "Batch B" },
				],
			}),
			"tasks_create_many",
		);
		const created = items(batch, "tasks_create_many");
		assert.equal(created.length, 2);
		batchA = created[0].task;
		batchB = created[1].task;
		assert.equal(batchA.title, "Batch A");
	});
	await check("tasks_create_many rejects a missing project_id", async () => {
		const error = failed(
			await client.callTool("tasks_create_many", {
				items: [{ title: "No project" }],
			}),
			"tasks_create_many missing project_id",
		);
		assert.match(error.message, /project_id/);
	});

	data.root = root;
	data.child = child;
	data.blocked = blocked;
	data.batchA = batchA;
	data.batchB = batchB;
}
