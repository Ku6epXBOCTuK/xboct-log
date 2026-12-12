import assert from "node:assert/strict";
import { failed, idOf, items, ok } from "../lib/suite.mjs";

export const title = "plans";

export async function run({ client, data, check }) {
	const { e2eId, auxId } = data;
	let { plan, planLeft, note } = data;
	let planRight;

	await check("tasks for a plan in two projects", async () => {
		planLeft = ok(
			await client.callTool("tasks_create", {
				project_id: e2eId,
				title: "Plan item E2E",
			}),
			"plan task e2e",
		);
		planRight = ok(
			await client.callTool("tasks_create", {
				project_id: auxId,
				title: "Plan item AUX",
			}),
			"plan task aux",
		);
	});
	await check("plans_create", async () => {
		plan = ok(
			await client.callTool("plans_create", {
				name: "E2E plan",
				description: "items from two projects",
			}),
			"plans_create",
		);
		assert.equal(plan.status, "backlog");
	});
	await check("plans_items_add and plans_list", async () => {
		ok(
			await client.callTool("plans_items_add", {
				plan_id: plan.id,
				task_ids: [idOf(planLeft), idOf(planRight)],
			}),
			"plans_items_add batch",
		);
		const list = ok(await client.callTool("plans_list", {}), "plans_list");
		const listed = items(list, "plans_list").find(
			(item) => item.id === plan.id,
		);
		assert.equal(listed.tasks_count, 2);
	});
	await check("plans_reorder and plans_get", async () => {
		const reordered = ok(
			await client.callTool("plans_reorder", {
				plan_id: plan.id,
				task_ids: [idOf(planRight), idOf(planLeft)],
			}),
			"plans_reorder",
		);
		assert.deepEqual(
			items(reordered, "plans_reorder").map((item) => item.key),
			[idOf(planRight), idOf(planLeft)],
		);
		const detail = ok(
			await client.callTool("plans_get", { plan_id: plan.id }),
			"plans_get",
		);
		assert.equal(detail.tasks_count, 2);
	});
	await check("plans_items_list follows the root order", async () => {
		const page = ok(
			await client.callTool("plans_items_list", { plan_id: plan.id }),
			"plans_items_list",
		);
		assert.deepEqual(
			page.items.map((item) => item.id),
			[idOf(planRight), idOf(planLeft)],
		);
		const first = ok(
			await client.callTool("plans_items_list", {
				plan_id: plan.id,
				limit: 1,
			}),
			"take the current plan task",
		);
		assert.deepEqual(
			first.items.map((item) => item.id),
			[idOf(planRight)],
		);
		const named = ok(
			await client.callTool("tasks_list", {
				plan_id: plan.id,
				include_plan_names: true,
			}),
			"tasks_list with plan_names",
		);
		assert.deepEqual(named.items[0].plan_names, [
			{ id: plan.id, name: "E2E plan" },
		]);
		const got = ok(
			await client.callTool("tasks_get", { task_id: idOf(planLeft) }),
			"tasks_get with plan_names",
		);
		assert.deepEqual(got.plan_names, [{ id: plan.id, name: "E2E plan" }]);
	});
	await check("plans_notes_add, list and edit", async () => {
		note = ok(
			await client.callTool("plans_notes_add", {
				plan_id: plan.id,
				task_id: idOf(planLeft),
				body: "note before the move",
			}),
			"plans_notes_add",
		);
		const listed = ok(
			await client.callTool("plans_notes_list", { plan_id: plan.id }),
			"plans_notes_list",
		);
		assert.ok(
			items(listed, "plans_notes_list").some((item) => item.id === note.id),
		);
		const edited = ok(
			await client.callTool("plans_notes_edit", {
				note_id: note.id,
				body: "note after the edit",
				expected_edited_at: note.created_at,
			}),
			"plans_notes_edit",
		);
		assert.equal(edited.body, "note after the edit");
		note = edited;
	});
	await check("a task move keeps the plan composition", async () => {
		const moved = ok(
			await client.callTool("tasks_move", {
				task_id: idOf(planLeft),
				project_id: auxId,
			}),
			"tasks_move plan item",
		);
		planLeft = moved.item ?? moved;
		const page = ok(
			await client.callTool("plans_items_list", { plan_id: plan.id }),
			"plans_items_list after the move",
		);
		assert.deepEqual(
			page.items.map((item) => item.id),
			[idOf(planRight), idOf(planLeft)],
		);
		const notes = ok(
			await client.callTool("plans_notes_list", { plan_id: plan.id }),
			"plans_notes_list after the move",
		);
		assert.ok(
			items(notes, "plans_notes_list").some(
				(item) => item.key === idOf(planLeft),
			),
		);
		const error = failed(
			await client.callTool("plans_reorder", {
				plan_id: plan.id,
				task_ids: ["E2E-9999", idOf(planRight), idOf(planLeft)],
			}),
			"plans_reorder stale key",
		);
		assert.equal(error.kind, "validation");
	});
	await check(
		"plan note history rejects stale edits and restores",
		async () => {
			const stale = failed(
				await client.callTool("plans_notes_edit", {
					note_id: note.id,
					body: "stale note",
					expected_edited_at: note.created_at,
				}),
				"plans_notes_edit stale",
			);
			assert.equal(stale.kind, "conflict");
			const current = ok(
				await client.callTool("plans_notes_list", { plan_id: plan.id }),
				"plans_notes_list after stale edit",
			);
			assert.equal(
				items(current, "plans_notes_list")[0].body,
				"note after the edit",
			);

			const revisions = ok(
				await client.callTool("plans_notes_revisions_list", {
					note_id: note.id,
				}),
				"plans_notes_revisions_list",
			);
			assert.ok(
				items(revisions, "plans_notes_revisions_list").some(
					(item) => item.body === "note before the move",
				),
			);

			note = ok(
				await client.callTool("plans_notes_edit", {
					note_id: note.id,
					body: "note after the stale check",
					expected_edited_at: note.edited_at,
				}),
				"plans_notes_edit with current version",
			);
			ok(
				await client.callTool("plans_notes_delete", { note_id: note.id }),
				"plans_notes_delete before restore",
			);
			assert.ok(
				items(
					ok(
						await client.callTool("plans_notes_list", { plan_id: plan.id }),
						"plans_notes_list after delete",
					),
					"plans_notes_list after delete",
				).length === 0,
			);
			const deleted = ok(
				await client.callTool("plans_notes_deleted_list", { plan_id: plan.id }),
				"plans_notes_deleted_list",
			);
			assert.ok(
				items(deleted, "plans_notes_deleted_list").some(
					(item) => item.id === note.id,
				),
			);
			const later = ok(
				await client.callTool("plans_notes_revisions_list", {
					note_id: note.id,
				}),
				"plans_notes_revisions_list after delete",
			);
			assert.equal(items(later, "plans_notes_revisions_list").length, 2);
			ok(
				await client.callTool("plans_notes_restore", { note_id: note.id }),
				"plans_notes_restore",
			);
			ok(
				await client.callTool("plans_notes_restore", { note_id: note.id }),
				"plans_notes_restore repeat",
			);
			const restored = ok(
				await client.callTool("plans_notes_list", { plan_id: plan.id }),
				"plans_notes_list after restore",
			);
			assert.equal(
				items(restored, "plans_notes_list")[0].body,
				"note after the stale check",
			);
			const remaining = ok(
				await client.callTool("plans_notes_deleted_list", { plan_id: plan.id }),
				"plans_notes_deleted_list after restore",
			);
			assert.equal(items(remaining, "plans_notes_deleted_list").length, 0);
		},
	);
	await check("plans_update", async () => {
		const updated = ok(
			await client.callTool("plans_update", {
				plan_id: plan.id,
				name: "E2E plan renamed",
				status: "active",
				expected_updated_at: plan.updated_at,
			}),
			"plans_update",
		);
		assert.equal(updated.name, "E2E plan renamed");
		assert.equal(updated.status, "active");
	});
	await check("plans_delete and deleted_list", async () => {
		ok(
			await client.callTool("plans_delete", { plan_id: plan.id }),
			"plans_delete",
		);
		for (const [label, args] of [
			["deleted_only", { deleted_only: true }],
			["include_deleted", { include_deleted: true }],
		]) {
			const result = ok(
				await client.callTool("plans_list", { ...args, q: plan.key }),
				`plans_list ${label}`,
			);
			assert.deepEqual(
				items(result, "plans_list").map((item) => item.id),
				[plan.id],
			);
		}
		const active = ok(
			await client.callTool("plans_list", { q: plan.key }),
			"plans_list without deleted",
		);
		assert.deepEqual(items(active, "plans_list"), []);
	});
	await check("plans_restore", async () => {
		ok(
			await client.callTool("plans_restore", { plan_id: plan.id }),
			"plans_restore",
		);
		const detail = ok(
			await client.callTool("plans_get", { plan_id: plan.id }),
			"plans_get after restore",
		);
		assert.equal(detail.tasks_count, 2);
	});
	await check("plans_notes_delete and plans_items_remove", async () => {
		ok(
			await client.callTool("plans_notes_delete", { note_id: note.id }),
			"plans_notes_delete",
		);
		ok(
			await client.callTool("plans_items_remove", {
				plan_id: plan.id,
				task_id: idOf(planLeft),
			}),
			"plans_items_remove",
		);
		const detail = ok(
			await client.callTool("plans_get", { plan_id: plan.id }),
			"plans_get after remove",
		);
		assert.equal(detail.tasks_count, 1);
	});

	data.plan = plan;
	data.planLeft = planLeft;
	data.note = note;
}
