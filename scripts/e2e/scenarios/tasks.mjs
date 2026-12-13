import assert from "node:assert/strict";
import { failed, idOf, items, ok } from "../lib/suite.mjs";

export const title = "tasks";

export async function run({ client, data, check }) {
	const { e2eId, auxId, root, child, blocked } = data;
	let { batchA } = data;

	await check("tasks_get", async () => {
		const task = ok(
			await client.callTool("tasks_get", { task_id: idOf(root) }),
			"tasks_get",
		);
		assert.equal(task.title, "Root task");
	});
	await check("tasks_get_many reports the missing id", async () => {
		const result = ok(
			await client.callTool("tasks_get_many", {
				task_ids: [idOf(root), idOf(child), "E2E-9999"],
			}),
			"tasks_get_many",
		);
		assert.equal(items(result, "tasks_get_many").length, 2);
		assert.deepEqual(result.missing, ["E2E-9999"]);
	});
	await check("tasks_list filters by tag and project", async () => {
		const page = ok(
			await client.callTool("tasks_list", {
				project_id: e2eId,
				tag: "e2e-renamed",
			}),
			"tasks_list tag",
		);
		assert.equal(page.total, 1);
		assert.equal(page.items[0].id, idOf(root));
	});
	await check("tasks_list filters by status and sorts", async () => {
		const page = ok(
			await client.callTool("tasks_list", {
				project_id: e2eId,
				status: ["blocked"],
				sort: "number",
				order: "asc",
				limit: 10,
			}),
			"tasks_list status",
		);
		assert.equal(page.items.length, 1);
		assert.equal(page.items[0].id, idOf(blocked));
	});
	await check(
		"tasks_list filters by code path and selects the reference",
		async () => {
			const page = ok(
				await client.callTool("tasks_list", {
					project_id: e2eId,
					code_path: "tasks/model.rs",
					fields: ["id", "code_path", "code_symbol"],
				}),
				"tasks_list code_path",
			);
			assert.equal(page.total, 1);
			assert.equal(page.items[0].code_symbol, "TaskField::as_str");
		},
	);
	await check("tasks_list finds typos and comment text with q", async () => {
		const fixture = ok(
			await client.callTool("tasks_create", {
				project_id: e2eId,
				title: "Search fixture",
				description: "retrive the payload",
			}),
			"tasks_create search fixture",
		);
		ok(
			await client.callTool("tasks_comments_add", {
				task_id: idOf(fixture),
				body: "The quick brown fox",
			}),
			"search fixture comment",
		);
		const typo = ok(
			await client.callTool("tasks_list", { project_id: e2eId, q: "retrieve" }),
			"tasks_list typo",
		);
		assert.ok(typo.items.some((item) => item.id === idOf(fixture)));
		const comment = ok(
			await client.callTool("tasks_list", { project_id: e2eId, q: "quik" }),
			"tasks_list comment typo",
		);
		assert.deepEqual(
			comment.items.map((item) => item.id),
			[idOf(fixture)],
		);
	});
	await check("tasks_options", async () => {
		const result = ok(
			await client.callTool("tasks_options", { project_id: e2eId, q: "Root" }),
			"tasks_options",
		);
		assert.ok(
			items(result, "tasks_options").some((item) => item.id === idOf(root)),
		);
	});
	await check("tags_list", async () => {
		const page = ok(
			await client.callTool("tags_list", { project_id: e2eId }),
			"tags_list",
		);
		assert.ok(
			items(page, "tags_list").some((item) => item.tag === "e2e-renamed"),
		);
	});
	await check("tags_dictionary", async () => {
		const result = ok(
			await client.callTool("tags_dictionary", {}),
			"tags_dictionary",
		);
		assert.ok(result.items.includes("e2e-renamed"));
	});
	await check("a new tag is created with the task in one call", async () => {
		const made = ok(
			await client.callTool("tasks_create", {
				project_id: e2eId,
				title: "Tagged in one call",
				tags: ["e2e-fresh"],
			}),
			"tasks_create with a new tag",
		);
		assert.deepEqual(made.tags, ["e2e-fresh"]);
		ok(
			await client.callTool("tags_update", {
				name: "e2e-fresh",
				patch: { archived: true },
			}),
			"archive the new tag",
		);
		const dictionary = ok(
			await client.callTool("tags_dictionary", {}),
			"tags_dictionary after archive",
		);
		assert.ok(!dictionary.items.includes("e2e-fresh"));
		const task = ok(
			await client.callTool("tasks_get", { task_id: idOf(made) }),
			"tasks_get tagged",
		);
		assert.deepEqual(task.tags, ["e2e-fresh"]);
	});
	await check("tasks_create and tasks_update set tags", async () => {
		const made = ok(
			await client.callTool("tasks_create", {
				project_id: e2eId,
				title: "Tagged task",
				tags: ["e2e-tag-a", "e2e-tag-b"],
			}),
			"tasks_create with tags",
		);
		assert.deepEqual(made.tags, ["e2e-tag-a", "e2e-tag-b"]);

		const updated = ok(
			await client.callTool("tasks_update", {
				task_id: idOf(made),
				patch: { tags: ["e2e-tag-a"] },
			}),
			"tasks_update tags",
		);
		assert.deepEqual(updated.tags, ["e2e-tag-a"]);

		const read = ok(
			await client.callTool("tasks_get", { task_id: idOf(made) }),
			"tasks_get tagged task",
		);
		assert.deepEqual(read.tags, ["e2e-tag-a"]);
	});
	await check("projects_get", async () => {
		const project = ok(
			await client.callTool("projects_get", { project_id: e2eId }),
			"projects_get",
		);
		assert.equal(project.name, "E2E");
	});
	await check("projects_list", async () => {
		const result = ok(
			await client.callTool("projects_list", { includeArchived: true }),
			"projects_list",
		);
		assert.ok(items(result, "projects_list").some((item) => item.id === e2eId));
	});
	await check("scopes_list", async () => {
		const result = ok(
			await client.callTool("scopes_list", { project_id: e2eId }),
			"scopes_list",
		);
		const scope = items(result, "scopes_list").find(
			(item) => item.name === "backend",
		);
		assert.ok(scope, "backend scope is missing");
	});
	await check("scopes_project_ids", async () => {
		const result = ok(
			await client.callTool("scopes_project_ids", {}),
			"scopes_project_ids",
		);
		assert.ok(items(result, "scopes_project_ids").includes(e2eId));
	});
	await check("scopes_get", async () => {
		const list = ok(
			await client.callTool("scopes_list", { project_id: e2eId }),
			"scopes_list",
		);
		const scope = items(list, "scopes_list").find(
			(item) => item.name === "backend",
		);
		const found = ok(
			await client.callTool("scopes_get", { scope_id: scope.id }),
			"scopes_get",
		);
		assert.equal(found.name, "backend");
	});

	await check("tasks_update", async () => {
		const result = ok(
			await client.callTool("tasks_update", {
				task_id: idOf(child),
				priority: "critical",
				assignee: "you",
			}),
			"tasks_update",
		);
		const task = result.item ?? result;
		assert.equal(task.priority, "critical");
		assert.equal(task.assignee, "you");
	});
	await check(
		"tasks_update keeps the path when the symbol changes",
		async () => {
			const result = ok(
				await client.callTool("tasks_update", {
					task_id: idOf(root),
					code_symbol: "TaskField::ALL",
				}),
				"tasks_update code_symbol",
			);
			const task = result.item ?? result;
			assert.equal(task.code_path, "crates/core/src/tasks/model.rs");
			assert.equal(task.code_symbol, "TaskField::ALL");
			const error = failed(
				await client.callTool("tasks_create", {
					project_id: e2eId,
					title: "No code path",
					code_symbol: "orphan",
				}),
				"tasks_create orphan symbol",
			);
			assert.match(error.message, /code_path/);
		},
	);
	await check("tasks_update_many", async () => {
		const result = ok(
			await client.callTool("tasks_update_many", {
				items: [{ task_id: idOf(batchA), title: "Batch A renamed" }],
			}),
			"tasks_update_many",
		);
		const first = items(result, "tasks_update_many")[0].task;
		assert.equal(first.title, "Batch A renamed");
	});
	await check("tasks_add_blocker and tasks_remove_blocker", async () => {
		ok(
			await client.callTool("tasks_add_blocker", {
				task_id: idOf(blocked),
				blocked_by: idOf(child),
			}),
			"tasks_add_blocker",
		);
		const removed = ok(
			await client.callTool("tasks_remove_blocker", {
				task_id: idOf(blocked),
				blocked_by: idOf(child),
			}),
			"tasks_remove_blocker",
		);
		const task = removed.item ?? removed;
		assert.deepEqual(task.blocked_by ?? [], []);
	});
	await check("tasks_add_link and tasks_remove_link", async () => {
		ok(
			await client.callTool("tasks_add_link", {
				task_id: idOf(root),
				link_type: "relates_to",
				target: idOf(child),
			}),
			"tasks_add_link",
		);
		ok(
			await client.callTool("tasks_remove_link", {
				task_id: idOf(root),
				link_type: "relates_to",
				target: idOf(child),
			}),
			"tasks_remove_link",
		);
	});
	await check("tasks_move", async () => {
		const oldId = idOf(batchA);
		const result = ok(
			await client.callTool("tasks_move", {
				task_id: oldId,
				project_id: auxId,
			}),
			"tasks_move",
		);
		const task = result.item ?? result;
		assert.equal(task.project_id, auxId);

		const error = failed(
			await client.callTool("tasks_get", { task_id: oldId }),
			"old id after tasks_move",
		);
		assert.ok(
			error.message.includes(`moved to ${task.id} in project ${auxId}`),
			`unexpected hint: ${error.message}`,
		);
		batchA = task;
	});

	data.batchA = batchA;
}
