import assert from "node:assert/strict";
import {
	ensureBinary,
	errorOf,
	McpClient,
	startServer,
	stopServer,
	valueOf,
	waitForHealth,
} from "./mcp.mjs";

export function idOf(task) {
	return task.id ?? task.key;
}

export function ok(result, label) {
	assert.notEqual(
		result.isError,
		true,
		`${label}: ${JSON.stringify(valueOf(result))}`,
	);
	return valueOf(result);
}

export function failed(result, label) {
	assert.equal(
		result.isError,
		true,
		`${label}: expected an error, got ${JSON.stringify(valueOf(result))}`,
	);
	return errorOf(result);
}

export function items(value, label) {
	const list = Array.isArray(value) ? value : value?.items;
	assert.ok(
		Array.isArray(list),
		`${label}: expected items, got ${JSON.stringify(value)}`,
	);
	return list;
}

export function createFixture() {
	return {
		e2eId: null,
		auxId: null,
		root: null,
		child: null,
		blocked: null,
		batchA: null,
		batchB: null,
		plan: null,
		planLeft: null,
		note: null,
		document: null,
		attachment: null,
	};
}

export function createRunner() {
	const failures = [];
	let passed = 0;
	return {
		async check(label, run) {
			try {
				await run();
				passed += 1;
				console.log(`  ok ${label}`);
			} catch (error) {
				failures.push({ label, error });
				console.log(`  FAIL ${label}`);
				console.log(`       ${error.message.split("\n").join("\n       ")}`);
			}
		},
		finish(prefix = "") {
			const errors = failures.length;
			console.log(`\n${prefix}${passed} passed, ${errors} failed`);
			if (errors > 0) {
				for (const failure of failures) {
					console.log(`- ${failure.label}: ${failure.error.message}`);
				}
				process.exitCode = 1;
			}
		},
	};
}

export async function runSuite({ port, scenarios }) {
	ensureBinary();
	const server = startServer({ port });
	const client = new McpClient(server.base);
	try {
		await waitForHealth(server.base);
		const init = await client.initialize();
		console.log(
			`mcp e2e against ${server.base}, protocol ${init.protocolVersion}`,
		);
		const tools = await client.listTools();
		const calledTools = new Set();
		const rawCall = client.callTool.bind(client);
		client.callTool = async (name, args = {}) => {
			calledTools.add(name);
			return rawCall(name, args);
		};

		const runner = createRunner();
		const ctx = {
			client,
			tools,
			data: createFixture(),
			check: runner.check,
		};
		for (const { title, run } of scenarios) {
			console.log(`\n${title}`);
			await run(ctx);
		}
		await runner.check("every listed tool is exercised", () => {
			const missing = tools
				.map((tool) => tool.name)
				.filter((name) => !calledTools.has(name));
			assert.deepEqual(missing, [], `never called: ${missing.join(", ")}`);
		});
		runner.finish();
	} finally {
		await stopServer(server);
	}
}
