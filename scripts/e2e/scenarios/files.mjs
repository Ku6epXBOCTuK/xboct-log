import assert from "node:assert/strict";
import { textOf } from "../lib/mcp.mjs";
import { failed, idOf, items, ok } from "../lib/suite.mjs";

const B64 = Buffer.from("hello from the e2e suite\n").toString("base64");

export const title = "attachments and backups";

export async function run({ client, data, check }) {
	const { root, child } = data;
	let { attachment } = data;

	await check("tasks_create with a file and a link", async () => {
		const created = ok(
			await client.callTool("tasks_create", {
				project_id: root.project_id,
				title: "created with extras",
				attachments: [{ filename: "note.txt", content_base64: B64 }],
				links: [{ field: "relates_to", target: idOf(root) }],
			}),
			"tasks_create with extras",
		);
		assert.equal(created.attachments.length, 1);
		assert.deepEqual(created.links, [
			{ field: "relates_to", target: idOf(root) },
		]);
		const stored = ok(
			await client.callTool("tasks_get", { task_id: created.id }),
			"tasks_get after creation with extras",
		);
		assert.equal(stored.attachments_count, 1);
		assert.deepEqual(stored.relates_to, [idOf(root)]);
	});
	await check("tasks_create with a bad link creates no task", async () => {
		const before = ok(
			await client.callTool("tasks_list", { limit: 100 }),
			"tasks_list before a bad create",
		);
		const error = failed(
			await client.callTool("tasks_create", {
				project_id: root.project_id,
				title: "bad extras",
				attachments: [{ filename: "note.txt", content_base64: B64 }],
				links: [{ field: "relates_to", target: "LOG-99999" }],
			}),
			"tasks_create with a bad target",
		);
		assert.match(error.message, /LOG-99999/);
		const after = ok(
			await client.callTool("tasks_list", { limit: 100 }),
			"tasks_list after a bad create",
		);
		assert.equal(after.total, before.total);
	});
	await check("attachments_add", async () => {
		const result = ok(
			await client.callTool("attachments_add", {
				task_id: idOf(root),
				filename: "note.txt",
				content_base64: B64,
			}),
			"attachments_add",
		);
		attachment = result.item;
		assert.equal(attachment.file_name, "note.txt");
	});
	await check("attachments_list", async () => {
		const result = ok(
			await client.callTool("attachments_list", { task_id: idOf(root) }),
			"attachments_list",
		);
		assert.ok(
			items(result, "attachments_list").some(
				(item) => item.id === attachment.id,
			),
		);
	});
	await check("attachments_verify", async () => {
		const result = ok(
			await client.callTool("attachments_verify", { task_id: idOf(root) }),
			"attachments_verify",
		);
		assert.ok(Array.isArray(result.ok));
		assert.deepEqual(result.missing, []);
	});
	await check("attachments_read", async () => {
		const result = await client.callTool("attachments_read", {
			attachment_id: attachment.id,
		});
		assert.notEqual(result.isError, true);
		assert.match(textOf(result), /hello from the e2e suite/);
	});
	await check("attachments_move", async () => {
		const result = ok(
			await client.callTool("attachments_move", {
				attachment_id: attachment.id,
				task_id: idOf(child),
			}),
			"attachments_move",
		);
		assert.equal(result.item.task_id, idOf(child));
		assert.equal(result.previous_task_id, idOf(root));
	});
	let copy;
	await check("attachments_copy", async () => {
		const result = ok(
			await client.callTool("attachments_copy", {
				attachment_id: attachment.id,
				task_id: idOf(root),
			}),
			"attachments_copy",
		);
		copy = result.item;
		assert.notEqual(copy.id, attachment.id);
	});
	await check("attachments_delete and deleted_list and restore", async () => {
		ok(
			await client.callTool("attachments_delete", { attachment_id: copy.id }),
			"attachments_delete",
		);
		const deleted = ok(
			await client.callTool("attachments_deleted_list", {
				task_id: idOf(root),
			}),
			"attachments_deleted_list",
		);
		assert.ok(
			items(deleted, "attachments_deleted_list").some(
				(item) => item.id === copy.id,
			),
		);
		const restored = ok(
			await client.callTool("attachments_restore", { attachment_id: copy.id }),
			"attachments_restore",
		);
		assert.equal(restored.deleted_at, null);
	});
	await check("attachments_purge", async () => {
		ok(
			await client.callTool("attachments_delete", { attachment_id: copy.id }),
			"attachments_delete before purge",
		);
		const result = ok(
			await client.callTool("attachments_purge", { attachment_id: copy.id }),
			"attachments_purge",
		);
		assert.equal(result.id, copy.id);
	});

	let backupName;
	await check("backup_create", async () => {
		const result = ok(
			await client.callTool("backup_create", {}),
			"backup_create",
		);
		assert.equal(
			result.path,
			undefined,
			"backup_create must not return a path",
		);
		assert.equal(result.kind, "manual");
		assert.ok(result.name.endsWith(".db"), `unexpected name ${result.name}`);
		assert.ok(result.size > 0, "the fresh backup is empty");
		assert.equal(typeof result.mtime, "string");
		backupName = result.name;
	});
	await check("backup_list", async () => {
		const result = ok(await client.callTool("backup_list", {}), "backup_list");
		const listed = items(result, "backup_list");
		assert.ok(listed.every((item) => item.path === undefined));
		const names = listed.map((item) => item.name);
		assert.ok(names.includes(backupName), "the fresh backup is not listed");
	});

	data.attachment = attachment;
}
