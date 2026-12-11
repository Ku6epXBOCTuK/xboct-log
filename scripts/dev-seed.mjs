import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, rmSync } from "node:fs";
import { dirname, join } from "node:path";
import { backup, DatabaseSync } from "node:sqlite";
import {
	ensureBinary,
	McpClient,
	startServer,
	stopServer,
	waitForHealth,
} from "./e2e/lib/mcp.mjs";
import { readProfile } from "./seed/profile.mjs";

const ROOT = join(import.meta.dirname, "..");
const DB = process.env.XBOCT_LOG_DEV_DB ?? join(ROOT, ".dev", "xboct-log.db");
const PORT = Number(process.env.DEV_SEED_PORT ?? 47283);
const B64 = Buffer.from("sample attachment\n").toString("base64");
const LETTERS = "abcdefghijklmnopqrstuvwxyz ";

function argument(name) {
	const args = process.argv.slice(2);
	const index = args.indexOf(name);
	return index === -1 ? undefined : args[index + 1];
}

const profilePath =
	argument("--profile") ??
	join(ROOT, "scripts", "seed", "profile.example.json");
const profile = readProfile(readFileSync(profilePath, "utf8"));
const seed = Number(argument("--seed") ?? "1234");
let draws = 0;

function random(limit) {
	if (limit <= 0) return 0;
	draws += 1;
	const digest = createHash("sha256")
		.update(`${seed}:${draws}`)
		.digest()
		.readUInt32BE(0);
	return digest % limit;
}

function text(range) {
	const length = range.min + random(range.max - range.min + 1);
	let value = "T";
	while (value.length < length) {
		value += LETTERS[random(LETTERS.length)];
	}
	return value.slice(0, length);
}

function pool(counts) {
	return Object.entries(counts).flatMap(([value, count]) =>
		Array.from({ length: count }, () => value),
	);
}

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

	const projects = [];
	for (let index = 0; index < profile.rows.projects; index += 1) {
		projects.push(
			value(
				await client.callTool("projects_create", {
					name: `Sample ${index}`,
					prefix: `SMP${index}`,
				}),
			),
		);
	}
	const main = projects[0];
	const archive = projects[projects.length - 1];
	if (projects.length > 1) {
		value(
			await client.callTool("projects_update", {
				project_id: archive.id,
				patch: { archived: true },
			}),
		);
	}

	const scopes = [];
	for (let index = 0; index < profile.rows.scopes; index += 1) {
		scopes.push(
			value(
				await client.callTool("scopes_create", {
					project_id: main.id,
					name: `scope-${index}`,
				}),
			),
		);
	}
	const tags = [];
	for (let index = 0; index < profile.rows.tags; index += 1) {
		tags.push(
			value(await client.callTool("tags_create", { name: `sample${index}` })),
		);
	}

	const statusPool = pool(profile.statuses);
	const priorityPool = pool(profile.priorities);
	const documentKindPool = pool(profile.documentKinds);
	const planStatusPool = pool(profile.planStatuses);
	const epics = [];
	for (let index = 0; index < profile.relations.epics; index += 1) {
		epics.push(
			value(
				await client.callTool("tasks_create", {
					project_id: main.id,
					title: text(profile.lengths.title),
					is_epic: true,
				}),
			),
		);
	}
	const tasks = [];
	for (
		let index = 0;
		index < profile.rows.tasks - profile.relations.epics;
		index += 1
	) {
		const description = text(profile.lengths.description);
		const hasDescription =
			index >= profile.nulls.description && description !== "";
		const tag =
			profile.relations.taskTags > index && tags.length > 0
				? [tags[index % tags.length].name]
				: [];
		tasks.push(
			value(
				await client.callTool("tasks_create", {
					project_id: main.id,
					title: text(profile.lengths.title),
					status: statusPool[random(statusPool.length)],
					priority: priorityPool[random(priorityPool.length)],
					...(hasDescription ? { description } : {}),
					...(scopes.length > 0
						? { scope: scopes[index % scopes.length].name }
						: {}),
					...(tag.length > 0 ? { tags: tag } : {}),
					...(epics.length > 0
						? { epic_id: epics[index % epics.length].id }
						: {}),
				}),
			),
		);
	}
	for (let index = 0; index < profile.relations.blockers; index += 1) {
		value(
			await client.callTool("tasks_add_blocker", {
				task_id: tasks[(index + 1) % tasks.length].id,
				blocked_by: tasks[index % tasks.length].id,
			}),
		);
	}

	const documents = [];
	for (let index = 0; index < profile.rows.documents; index += 1) {
		documents.push(
			value(
				await client.callTool("documents_create", {
					project_id: main.id,
					kind:
						documentKindPool.length > 0
							? documentKindPool[index % documentKindPool.length]
							: "adr",
					title: text(profile.lengths.title),
					body: text(profile.lengths.documentBody),
				}),
			),
		);
	}
	const plans = [];
	for (let index = 0; index < profile.rows.plans; index += 1) {
		plans.push(
			value(
				await client.callTool("plans_create", {
					name: `Sample plan ${index}`,
					description: "Sample generated plan",
					status:
						planStatusPool.length > 0
							? planStatusPool[index % planStatusPool.length]
							: "backlog",
				}),
			),
		);
	}

	const liveTasks = tasks.slice(profile.deleted.tasks);
	const liveDocuments = documents.slice(profile.deleted.documents);
	const livePlans = plans.slice(profile.deleted.plans);
	for (let index = 0; index < profile.relations.planItems; index += 1) {
		if (liveTasks.length === 0 || livePlans.length === 0) break;
		value(
			await client.callTool("plans_items_add", {
				plan_id: livePlans[index % livePlans.length].id,
				task_ids: [
					liveTasks[Math.floor(index / livePlans.length) % liveTasks.length].id,
				],
			}),
		);
	}
	for (let index = 0; index < profile.relations.planDocuments; index += 1) {
		if (liveDocuments.length === 0 || livePlans.length === 0) break;
		value(
			await client.callTool("plans_documents_link", {
				plan_id: livePlans[index % livePlans.length].id,
				document_id:
					liveDocuments[
						Math.floor(index / livePlans.length) % liveDocuments.length
					].id,
			}),
		);
	}
	if (liveTasks.length > 0 && livePlans.length > 0) {
		value(
			await client.callTool("plans_notes_add", {
				plan_id: livePlans[0].id,
				task_id: liveTasks[0].id,
				body: "Sample plan note",
			}),
		);
	}
	for (let index = 0; index < profile.relations.comments; index += 1) {
		value(
			await client.callTool("tasks_comments_add", {
				task_id: liveTasks[index % liveTasks.length].id,
				body: "Sample comment",
			}),
		);
	}

	for (const task of tasks.slice(0, profile.deleted.tasks)) {
		value(await client.callTool("tasks_delete", { task_id: task.id }));
	}
	for (const document of documents.slice(0, profile.deleted.documents)) {
		value(
			await client.callTool("documents_delete", { document_id: document.id }),
		);
	}
	for (const plan of plans.slice(0, profile.deleted.plans)) {
		value(await client.callTool("plans_delete", { plan_id: plan.id }));
	}

	const attachments = [];
	for (let index = 0; index < profile.rows.attachments; index += 1) {
		attachments.push(
			value(
				await client.callTool("attachments_add", {
					task_id: liveTasks[index % liveTasks.length].id,
					filename: `sample${index}.txt`,
					content_base64: B64,
				}),
			),
		);
	}
	for (const attachment of attachments.slice(0, profile.deleted.attachments)) {
		value(
			await client.callTool("attachments_delete", {
				attachment_id: attachment.item.id,
			}),
		);
	}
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
	`shape: ${profile.rows.tasks} tasks, ${profile.deleted.tasks} deleted, seed ${seed}`,
);
console.log(
	"restart the dev server if it is running to pick up the new database",
);
