import assert from "node:assert/strict";
import { rmSync } from "node:fs";
import { join } from "node:path";
import {
	ensureBinary,
	startServer,
	stopServer,
	waitForHealth,
} from "./lib/mcp.mjs";

const PORT = Number(process.env.E2E_HOOK_PORT ?? 47282);
const dataDir = join(process.cwd(), ".dev", "e2e", "hook-data");
const failures = [];
let passed = 0;
let base = "";

async function check(label, run) {
	try {
		await run();
		passed += 1;
		console.log(`  ok ${label}`);
	} catch (error) {
		failures.push({ label, error });
		console.log(`  FAIL ${label}`);
		console.log(`       ${error.message.split("\n").join("\n       ")}`);
	}
}

async function post(path, body, client) {
	const headers = { "content-type": "application/json" };
	if (client) headers["x-xboct-client"] = client;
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

rmSync(dataDir, { recursive: true, force: true });
ensureBinary();
const server = startServer({ port: PORT, dataDir });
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
	});
	assert.equal(foreign.status, 200, JSON.stringify(foreign.value));
	const first = await task(project.value.id, "Closed by number");
	const second = await task(project.value.id, "Closed by full id");
	const outside = await task(foreign.value.id, "Foreign task");

	const hook = (body, client) => post("/api/hook", body, client);
	const reason = "fixed";
	const remote = "git@github.com:acme/hook-e2e.git";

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

	await check("rejects an unknown repository", async () => {
		const response = await hook({
			remote: "github.com/acme/missing",
			tasks: [1],
			reason,
		});
		assert.equal(response.status, 404, JSON.stringify(response.value));
		assert.equal(response.value.kind, "not_found");
		assert.match(response.value.message, /set repo on the target project/);
	});

	await check("rejects an invalid payload", async () => {
		const malformed = await hook("not json");
		assert.equal(malformed.status, 400, JSON.stringify(malformed.value));
		assert.equal(malformed.value.kind, "validation");

		const badRemote = await hook({
			remote: "github.com/acme",
			tasks: [1],
			reason,
		});
		assert.equal(badRemote.status, 400, JSON.stringify(badRemote.value));
		assert.equal(badRemote.value.kind, "validation");
	});

	await check("rejects a task from another project", async () => {
		const response = await hook({
			remote,
			tasks: [outside.id],
			reason,
		});
		assert.equal(response.status, 400, JSON.stringify(response.value));
		assert.equal(response.value.kind, "validation");
		assert.match(response.value.message, /does not belong to project HOK/);
		const current = await post("/api/tasks_get", { task_id: outside.id });
		assert.equal(current.value.status, "backlog");
	});

	await check("reports a missing task in its own item", async () => {
		const response = await hook({
			remote,
			tasks: [999999],
			reason,
		});
		assert.equal(response.status, 200, JSON.stringify(response.value));
		assert.equal(response.value.succeeded, 0);
		assert.equal(response.value.failed, 1);
		assert.equal(response.value.items[0].error.kind, "not_found");
	});

	console.log(`\nhook: ${passed} passed, ${failures.length} failed`);
	if (failures.length > 0) process.exitCode = 1;
} finally {
	stopServer(server);
}
