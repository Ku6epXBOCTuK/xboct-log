import assert from "node:assert/strict";
import {
	ensureBinary,
	startServer,
	stopServer,
	waitForHealth,
} from "./lib/mcp.mjs";
import { createRunner } from "./lib/suite.mjs";

const PORT = Number(process.env.E2E_HOOK_PORT ?? 47282);
let base = "";
const runner = createRunner();
const { check } = runner;

async function post(path, body, client, token) {
	const headers = { "content-type": "application/json" };
	if (client) headers["x-xboct-client"] = client;
	if (token) headers.authorization = `Bearer ${token}`;
	const response = await fetch(`${base}${path}`, {
		method: "POST",
		headers,
		body: typeof body === "string" ? body : JSON.stringify(body),
	});
	const value = await response.json().catch(() => null);
	return { status: response.status, value };
}

async function task(projectId, title) {
	const response = await post("/api/tasks_create", {
		project_id: projectId,
		title,
	});
	assert.equal(response.status, 200, JSON.stringify(response.value));
	return response.value;
}

async function createToken(projectId, name) {
	const response = await post("/api/webhook_tokens_create", {
		project_id: projectId,
		name,
	});
	assert.equal(response.status, 200, JSON.stringify(response.value));
	assert.ok(response.value.token.startsWith("xbl_hook_"));
	return response.value;
}

ensureBinary();
const server = startServer({ port: PORT });
base = server.base;

try {
	await waitForHealth(server.base);
	console.log(`hook e2e against ${server.base}`);

	const project = await post("/api/projects_create", {
		name: "Hook e2e",
		prefix: "HOK",
		repo: "github.com/acme/hook-e2e",
	});
	assert.equal(project.status, 200, JSON.stringify(project.value));
	const foreign = await post("/api/projects_create", {
		name: "Foreign e2e",
		prefix: "FOR",
		repo: "github.com/acme/foreign-e2e",
	});
	assert.equal(foreign.status, 200, JSON.stringify(foreign.value));
	const first = await task(project.value.id, "Closed by number");
	const second = await task(project.value.id, "Closed by full id");
	const third = await task(project.value.id, "Closed by second token");
	const outside = await task(foreign.value.id, "Foreign task");

	const primary = await createToken(project.value.id, "ci");
	const secondary = await createToken(project.value.id, "ci-next");
	const foreignToken = await createToken(foreign.value.id, "ci");

	const hook = (body, client, token) => post("/api/hook", body, client, token);
	const reason = "fixed";
	const remote = "git@github.com:acme/hook-e2e.git";
	const foreignRemote = "github.com/acme/foreign-e2e";

	await check("requires a valid project hook token", async () => {
		const missing = await hook({
			remote,
			tasks: [first.number],
			reason,
		});
		assert.equal(missing.status, 401, JSON.stringify(missing.value));
		assert.equal(missing.value.kind, "unauthorized");

		const invalid = "xbl_hook_not-a-real-token";
		const rejected = await hook(
			{ remote, tasks: [first.number], reason },
			"git-hook",
			invalid,
		);
		assert.equal(rejected.status, 401, JSON.stringify(rejected.value));
		assert.equal(rejected.value.kind, "unauthorized");
		assert.ok(!JSON.stringify(rejected.value).includes(invalid));
	});

	await check(
		"closes bare numbers and full ids from the repository",
		async () => {
			const response = await hook(
				{
					remote,
					tasks: [first.number, second.id],
					reason,
				},
				"git-hook",
				primary.token,
			);
			assert.equal(response.status, 200, JSON.stringify(response.value));
			assert.equal(response.value.succeeded, 2);
			assert.equal(response.value.failed, 0);
			for (const id of [first.id, second.id]) {
				const current = await post("/api/tasks_get", { task_id: id });
				assert.equal(current.value.status, "done");
			}
		},
	);

	await check("records the caller in activity", async () => {
		const response = await post("/api/activity_list", { op: "hook" });
		assert.equal(response.status, 200, JSON.stringify(response.value));
		assert.ok(response.value.items.length >= 2);
		for (const item of response.value.items) {
			assert.equal(item.client, "git-hook");
		}
	});

	await check(
		"rejects a repository that does not match the token",
		async () => {
			const response = await hook(
				{
					remote: "github.com/acme/missing",
					tasks: [1],
					reason,
				},
				undefined,
				primary.token,
			);
			assert.equal(response.status, 403, JSON.stringify(response.value));
			assert.equal(response.value.kind, "forbidden");
			assert.match(
				response.value.message,
				/does not match the project repository/,
			);

			const bound = await hook(
				{ remote, tasks: [first.number], reason },
				undefined,
				foreignToken.token,
			);
			assert.equal(bound.status, 403, JSON.stringify(bound.value));
			const cross = await hook(
				{
					remote: foreignRemote,
					tasks: [outside.number],
					reason,
				},
				undefined,
				primary.token,
			);
			assert.equal(cross.status, 403, JSON.stringify(cross.value));
		},
	);

	await check("rejects an invalid payload", async () => {
		const malformed = await hook("not json", undefined, primary.token);
		assert.equal(malformed.status, 400, JSON.stringify(malformed.value));
		assert.equal(malformed.value.kind, "validation");

		const badRemote = await hook(
			{
				remote: "github.com/acme",
				tasks: [1],
				reason,
			},
			undefined,
			primary.token,
		);
		assert.equal(badRemote.status, 400, JSON.stringify(badRemote.value));
		assert.equal(badRemote.value.kind, "validation");
	});

	await check("rejects a task from another project", async () => {
		const response = await hook(
			{
				remote,
				tasks: [outside.id],
				reason,
			},
			undefined,
			primary.token,
		);
		assert.equal(response.status, 400, JSON.stringify(response.value));
		assert.equal(response.value.kind, "validation");
		assert.match(response.value.message, /does not belong to project HOK/);
		const current = await post("/api/tasks_get", { task_id: outside.id });
		assert.equal(current.value.status, "backlog");
	});

	await check("reports a missing task in its own item", async () => {
		const response = await hook(
			{
				remote,
				tasks: [999999],
				reason,
			},
			undefined,
			primary.token,
		);
		assert.equal(response.status, 200, JSON.stringify(response.value));
		assert.equal(response.value.succeeded, 0);
		assert.equal(response.value.failed, 1);
		assert.equal(response.value.items[0].error.kind, "not_found");
	});

	await check("rotates tokens and keeps revoked history", async () => {
		const revoked = await post("/api/webhook_tokens_revoke", {
			token_id: primary.id,
		});
		assert.equal(revoked.status, 200, JSON.stringify(revoked.value));
		assert.ok(revoked.value.revoked_at);

		const rejected = await hook(
			{ remote, tasks: [third.number], reason },
			undefined,
			primary.token,
		);
		assert.equal(rejected.status, 401, JSON.stringify(rejected.value));

		const closed = await hook(
			{ remote, tasks: [third.number], reason },
			"git-hook",
			secondary.token,
		);
		assert.equal(closed.status, 200, JSON.stringify(closed.value));
		assert.equal(closed.value.succeeded, 1);

		const listed = await post("/api/webhook_tokens_list", {
			project_id: project.value.id,
		});
		assert.equal(listed.status, 200, JSON.stringify(listed.value));
		assert.equal(listed.value.items.length, 2);
		assert.equal(
			listed.value.items.filter((item) => item.revoked_at).length,
			1,
		);
		const text = JSON.stringify(listed.value);
		assert.ok(!text.includes(primary.token));
		assert.ok(!text.includes(secondary.token));
	});

	runner.finish("hook: ");
} finally {
	await stopServer(server);
}
