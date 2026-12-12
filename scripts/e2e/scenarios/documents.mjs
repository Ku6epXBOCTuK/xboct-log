import assert from "node:assert/strict";
import { failed, idOf, items, ok } from "../lib/suite.mjs";

export const title = "documents";

export async function run({ client, data, check }) {
	const { e2eId, auxId, plan, planLeft } = data;
	let { document } = data;

	await check(
		"documents_create, documents_get and documents_list",
		async () => {
			document = ok(
				await client.callTool("documents_create", {
					project_id: e2eId,
					kind: "adr",
					title: "Use sqlite",
					body: "first body",
					source_file: "docs/adr/001.md",
				}),
				"documents_create",
			);
			assert.equal(document.status, "draft");
			const found = ok(
				await client.callTool("documents_get", {
					document_id: document.id,
				}),
				"documents_get",
			);
			assert.equal(found.key, document.key);
			const byKey = ok(
				await client.callTool("documents_get", {
					document_id: document.key,
				}),
				"documents_get by key",
			);
			assert.equal(byKey.id, document.id);
			const list = ok(
				await client.callTool("documents_list", { project_id: e2eId }),
				"documents_list",
			);
			assert.ok(list.total >= 1);
			const item = items(list, "documents_list").find(
				(entry) => entry.id === document.id,
			);
			assert.equal(item.short_body, "first body");
			assert.equal(item.body, undefined);
			const full = ok(
				await client.callTool("documents_list", {
					project_id: e2eId,
					include_body: true,
					fields: ["id", "body"],
					limit: 1,
				}),
				"documents_list with body",
			);
			assert.equal(full.total, list.total);
			assert.equal(full.items.length, 1);
			assert.equal(full.items[0].body, "first body");
			assert.equal(full.items[0].title, undefined);
			const filtered = ok(
				await client.callTool("documents_list", {
					project_id: [e2eId, auxId],
					kind: "adr",
					status: "draft",
					q: "ADR/001",
					sort: "title",
					order: "desc",
					fields: ["id", "title", "key"],
				}),
				"documents_list with filters",
			);
			assert.equal(filtered.total, 1);
			assert.equal(filtered.items[0].id, document.id);
			assert.equal(filtered.items[0].title, "Use sqlite");
		},
	);
	await check("documents_update and documents_revisions_list", async () => {
		const stale = document.updated_at;
		const updated = ok(
			await client.callTool("documents_update", {
				document_id: document.id,
				body: "second version",
				status: "accepted",
				expected_updated_at: stale,
			}),
			"documents_update",
		);
		assert.equal(updated.body, "second version");
		assert.equal(updated.status, "accepted");
		document = updated;
		const error = failed(
			await client.callTool("documents_update", {
				document_id: document.id,
				body: "a concurrent edit",
				expected_updated_at: stale,
			}),
			"documents_update stale edit",
		);
		assert.equal(error.kind, "conflict");
		const current = ok(
			await client.callTool("documents_get", {
				document_id: document.id,
			}),
			"documents_get after a stale edit",
		);
		assert.equal(current.body, "second version");
		const revisions = ok(
			await client.callTool("documents_revisions_list", {
				document_id: document.id,
			}),
			"documents_revisions_list",
		);
		assert.ok(
			items(revisions, "documents_revisions_list").some(
				(item) => item.body === "first body",
			),
		);
	});
	await check(
		"plans_documents_link, plans_documents_list and plans_documents_unlink",
		async () => {
			ok(
				await client.callTool("plans_documents_link", {
					plan_id: plan.id,
					document_id: document.key,
				}),
				"plans_documents_link",
			);
			const linked = ok(
				await client.callTool("plans_documents_list", {
					plan_id: plan.id,
				}),
				"plans_documents_list",
			);
			assert.ok(
				items(linked, "plans_documents_list").some(
					(item) => item.id === document.id,
				),
			);
			const preview = items(linked, "plans_documents_list").find(
				(item) => item.id === document.id,
			);
			assert.equal(preview.short_body, "second version");
			assert.equal(preview.body, undefined);
			const withBody = ok(
				await client.callTool("plans_documents_list", {
					plan_id: plan.id,
					include_body: true,
				}),
				"plans_documents_list with body",
			);
			assert.equal(
				items(withBody, "plans_documents_list").find(
					(item) => item.id === document.id,
				).body,
				"second version",
			);
			ok(
				await client.callTool("plans_documents_unlink", {
					plan_id: plan.id,
					document_id: document.key.toLowerCase(),
				}),
				"plans_documents_unlink",
			);
			const after = ok(
				await client.callTool("plans_documents_list", {
					plan_id: plan.id,
				}),
				"plans_documents_list after unlink",
			);
			assert.ok(
				!items(after, "plans_documents_list").some(
					(item) => item.id === document.id,
				),
			);
		},
	);
	await check(
		"a cross-project document link survives a task move",
		async () => {
			const foreign = ok(
				await client.callTool("documents_create", {
					project_id: auxId,
					kind: "spec",
					title: "Decision from another project",
					body: "linked across projects",
				}),
				"documents_create in aux",
			);
			ok(
				await client.callTool("plans_documents_link", {
					plan_id: plan.id,
					document_id: foreign.id,
				}),
				"plans_documents_link across projects",
			);
			ok(
				await client.callTool("tasks_move", {
					task_id: idOf(planLeft),
					project_id: e2eId,
				}),
				"tasks_move with a document link",
			);
			const linked = ok(
				await client.callTool("plans_documents_list", {
					plan_id: plan.id,
				}),
				"plans_documents_list after the move",
			);
			assert.ok(
				items(linked, "plans_documents_list").some(
					(item) => item.id === foreign.id,
				),
			);
			ok(
				await client.callTool("plans_documents_unlink", {
					plan_id: plan.id,
					document_id: foreign.id,
				}),
				"plans_documents_unlink across projects",
			);
		},
	);
	await check("documents_delete and deleted_list", async () => {
		ok(
			await client.callTool("documents_delete", {
				document_id: document.id,
			}),
			"documents_delete",
		);
		const deleted = ok(
			await client.callTool("documents_list", {
				deleted_only: true,
				project_id: e2eId,
				q: document.key,
				fields: "id,key,deleted_at",
			}),
			"documents_list deleted_only",
		);
		assert.deepEqual(
			items(deleted, "documents_list").map((item) => item.id),
			[document.id],
		);
		const active = ok(
			await client.callTool("documents_list", {
				project_id: e2eId,
				q: document.key,
				fields: "id,key",
			}),
			"documents_list without deleted",
		);
		assert.deepEqual(items(active, "documents_list"), []);
	});
	await check("documents_restore", async () => {
		ok(
			await client.callTool("documents_restore", {
				document_id: document.id,
			}),
			"documents_restore",
		);
	});

	data.document = document;
}
