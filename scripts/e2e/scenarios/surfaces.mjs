import assert from "node:assert/strict";
import { errorOf } from "../lib/mcp.mjs";
import { failed, idOf, items, ok } from "../lib/suite.mjs";

export const title = "resources and errors";

export async function run({ client, data, check }) {
	const { attachment, document, root, e2eId } = data;

	await check(
		"resources/list exposes both indexes and both items",
		async () => {
			const resources = await client.listResources();
			const uris = resources.map((item) => item.uri);
			assert.ok(uris.includes("xboct-log://attachments"));
			assert.ok(uris.includes(`xboct-log://attachment/${attachment.id}`));
			assert.ok(uris.includes("xboct-log://documents"));
			assert.ok(uris.includes(`xboct-log://document/${document.key}`));
		},
	);
	await check(
		"resources/templates/list exposes the document template",
		async () => {
			const templates = await client.listResourceTemplates();
			assert.ok(
				templates.some(
					(item) => item.uriTemplate === "xboct-log://document/{key_or_id}",
				),
			);
		},
	);
	await check("resources/read returns the attachment index", async () => {
		const contents = await client.readResource("xboct-log://attachments");
		const listed = JSON.parse(contents[0].text);
		assert.ok(Array.isArray(listed));
		assert.ok(listed.some((item) => item.id === attachment.id));
	});
	await check("resources/read returns the attachment bytes", async () => {
		const contents = await client.readResource(
			`xboct-log://attachment/${attachment.id}`,
		);
		assert.equal(
			Buffer.from(contents[0].blob, "base64").toString("utf8"),
			"hello from the e2e suite\n",
		);
	});
	await check("resources/read returns the document index", async () => {
		const contents = await client.readResource("xboct-log://documents");
		const listed = JSON.parse(contents[0].text);
		assert.ok(Array.isArray(listed));
		const entry = listed.find((item) => item.id === document.id);
		assert.equal(entry.key, document.key);
		assert.equal(entry.uri, `xboct-log://document/${document.key}`);
	});
	await check(
		"resources/read returns document text by key and id",
		async () => {
			const byKey = await client.readResource(
				`xboct-log://document/${document.key}`,
			);
			assert.equal(byKey[0].text, document.body);
			const byId = await client.readResource(
				`xboct-log://document/${document.id}`,
			);
			assert.equal(byId[0].text, document.body);
		},
	);

	await check("an unknown argument is rejected with a hint", async () => {
		const error = failed(
			await client.callTool("tasks_get", { task_id: idOf(root), nope: 1 }),
			"unknown argument",
		);
		assert.match(error.message, /nope/);
	});
	await check("a missing required argument is rejected", async () => {
		const error = failed(
			await client.callTool("tasks_create", { project_id: e2eId }),
			"missing title",
		);
		assert.match(error.message, /title/);
	});
	await check("an invalid enum is rejected", async () => {
		const error = failed(
			await client.callTool("tasks_create", {
				project_id: e2eId,
				title: "Bad priority",
				priority: "urgent",
			}),
			"invalid enum",
		);
		assert.match(error.message, /priority: unknown variant `urgent`/);
	});
	await check("a missing task is a not found error", async () => {
		const error = failed(
			await client.callTool("tasks_get", { task_id: "E2E-9999" }),
			"not found",
		);
		assert.equal(error.kind, "not_found");
	});
	await check("an unknown tool is rejected", async () => {
		let message;
		try {
			const result = await client.callTool("tasks_nope", {});
			assert.equal(result.isError, true);
			message = errorOf(result).message;
		} catch (error) {
			message = error.message;
		}
		assert.match(message, /nope|unknown|not found/i);
	});

	await check("xboct_log_tool_description", async () => {
		const result = ok(
			await client.callTool("xboct_log_tool_description", {
				query: "tasks_delete",
			}),
			"xboct_log_tool_description",
		);
		assert.equal(items(result, "xboct_log_tool_description").length, 1);
	});
	await check("xboct_log_call", async () => {
		const result = ok(
			await client.callTool("xboct_log_call", {
				tool: "tasks_list",
				args: { limit: 1 },
			}),
			"xboct_log_call",
		);
		assert.ok(items(result, "xboct_log_call").length <= 1);
	});
	await check("xboct_log_batch runs its steps in one call", async () => {
		const result = ok(
			await client.callTool("xboct_log_batch", {
				calls: [
					{ tool: "projects_get", args: { project_id: e2eId } },
					{ tool: "tasks_get", args: { task_id: idOf(root) } },
				],
			}),
			"xboct_log_batch",
		);
		const steps = items(result, "xboct_log_batch");
		assert.equal(steps.length, 2);
		assert.equal(steps[1].id, idOf(root));
	});
}
