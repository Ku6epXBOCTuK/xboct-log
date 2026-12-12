import assert from "node:assert/strict";
import { textOf } from "../lib/mcp.mjs";
import { idOf, items, ok } from "../lib/suite.mjs";

const B64 = Buffer.from("hello from the e2e suite\n").toString("base64");

export const title = "attachments and backups";

export async function run({ client, data, check }) {
	const { root, child } = data;
	let { attachment } = data;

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
		assert.equal(result.file_removed, true);
	});

	let backupName;
	await check("backup_create", async () => {
		const result = ok(
			await client.callTool("backup_create", {}),
			"backup_create",
		);
		assert.ok(result.path.endsWith(".db"), `unexpected path ${result.path}`);
		backupName = result.path;
	});
	await check("backup_list", async () => {
		const result = ok(await client.callTool("backup_list", {}), "backup_list");
		const names = items(result, "backup_list").map((item) => item.path);
		assert.ok(names.includes(backupName), "the fresh backup is not listed");
	});

	data.attachment = attachment;
}
