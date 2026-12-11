import { mkdirSync, rmSync } from "node:fs";
import { backup, DatabaseSync } from "node:sqlite";
import { dirname, join } from "node:path";
import {
	ensureBinary,
	McpClient,
	startServer,
	stopServer,
	waitForHealth,
} from "./e2e/lib/mcp.mjs";

const ROOT = join(import.meta.dirname, "..");
const DB = process.env.XBOCT_LOG_DEV_DB ?? join(ROOT, ".dev", "xboct-log.db");
const PORT = Number(process.env.DEV_SEED_PORT ?? 47283);
const B64 = Buffer.from("sample attachment\n").toString("base64");
const STATUSES = [
	"backlog",
	"open",
	"in-progress",
	"blocked",
	"done",
	"cancelled",
];

function value(result) {
	if (result.isError === true) {
		throw new Error(JSON.stringify(result));
	}
	return result.structuredContent;
}

ensureBinary();
const server = startServer({ port: PORT });
try {
	await waitForHealth(server.base);
	const client = new McpClient(server.base);
	await client.initialize();

	const project = value(
		await client.callTool("projects_create", {
			name: "Sample",
			prefix: "SMP",
		}),
	);
	const archive = value(
		await client.callTool("projects_create", {
			name: "Sample Archive",
			prefix: "SMPA",
		}),
	);
	value(
		await client.callTool("scopes_create", {
			project_id: project.id,
			name: "backend",
		}),
	);
	value(await client.callTool("tags_create", { name: "sample" }));

	const tasks = [];
	for (let index = 0; index < 60; index += 1) {
		tasks.push(
			value(
				await client.callTool("tasks_create", {
					project_id: project.id,
					title: `Sample task ${String(index + 1).padStart(3, "0")}`,
					status: STATUSES[index % STATUSES.length],
					priority: ["low", "medium", "high", "critical"][index % 4],
					scope: "backend",
					tags: ["sample"],
				}),
			),
		);
	}

	const epic = value(
		await client.callTool("tasks_create", {
			project_id: project.id,
			title: "Sample epic",
			is_epic: true,
		}),
	);
	value(
		await client.callTool("tasks_create", {
			project_id: project.id,
			title: "Sample epic child",
			epic_id: epic.id,
		}),
	);
	value(
		await client.callTool("tasks_add_blocker", {
			task_id: tasks[3].id,
			blocked_by: tasks[1].id,
		}),
	);
	value(
		await client.callTool("tasks_create", {
			project_id: archive.id,
			title: "Sample archived task",
			status: "open",
		}),
	);
	value(
		await client.callTool("projects_update", {
			project_id: archive.id,
			patch: { archived: true },
		}),
	);

	const document = value(
		await client.callTool("documents_create", {
			project_id: project.id,
			kind: "adr",
			title: "Sample ADR",
			body: "Sample decision record",
		}),
	);
	const plan = value(
		await client.callTool("plans_create", {
			name: "Sample plan",
			description: "Sample generated plan",
		}),
	);
	value(
		await client.callTool("plans_items_add", {
			plan_id: plan.id,
			task_ids: [tasks[0].id, tasks[1].id, epic.id],
		}),
	);
	value(
		await client.callTool("plans_notes_add", {
			plan_id: plan.id,
			task_id: tasks[0].id,
			body: "Sample plan note",
		}),
	);
	value(
		await client.callTool("plans_documents_link", {
			plan_id: plan.id,
			document_id: document.id,
		}),
	);

	const deleted = value(
		await client.callTool("tasks_create", {
			project_id: project.id,
			title: "Deleted sample task",
		}),
	);
	value(await client.callTool("tasks_delete", { task_id: deleted.id }));
	const attachment = value(
		await client.callTool("attachments_add", {
			task_id: tasks[2].id,
			filename: "sample.txt",
			content_base64: B64,
		}),
	);
	value(
		await client.callTool("attachments_delete", {
			attachment_id: attachment.item.id,
		}),
	);
} finally {
	await stopServer(server, { keep: true });
}

mkdirSync(dirname(DB), { recursive: true });
for (const suffix of ["", "-wal", "-shm"]) {
	rmSync(`${DB}${suffix}`, { force: true });
}
const generated = new DatabaseSync(join(server.dataDir, "xboct-log.db"), {
	readOnly: true,
});
try {
	await backup(generated, DB);
} finally {
	generated.close();
}
rmSync(server.dataDir, { recursive: true, force: true });
console.log(`generated sample data in ${DB}`);
console.log(
	"restart the dev server if it is running to pick up the new database",
);
