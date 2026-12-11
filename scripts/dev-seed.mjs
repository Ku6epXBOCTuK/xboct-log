import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, rmSync } from "node:fs";
import { backup, DatabaseSync } from "node:sqlite";
import { dirname, join } from "node:path";
import { z } from "zod";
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
const PRIORITIES = ["low", "medium", "high", "critical"];
const LETTERS = "abcdefghijklmnopqrstuvwxyz ";

const LengthRange = z.object({
	min: z.number().int().min(0).max(10_000),
	max: z.number().int().min(0).max(10_000),
});

const Profile = z
	.object({
		version: z.literal(1),
		tasks: z.number().int().min(2).max(10_000),
		statuses: z.record(z.string(), z.number().int().nonnegative()),
		priorities: z.record(z.string(), z.number().int().nonnegative()),
		titleLength: LengthRange,
		descriptionLength: LengthRange,
		deletedTasks: z.number().int().nonnegative(),
	})
	.superRefine((value, ctx) => {
		const statusTotal = Object.values(value.statuses).reduce(
			(sum, count) => sum + count,
			0,
		);
		const priorityTotal = Object.values(value.priorities).reduce(
			(sum, count) => sum + count,
			0,
		);
		if (statusTotal !== value.tasks) {
			ctx.addIssue({
				code: "custom",
				message: "status counts must sum to tasks",
				path: ["statuses"],
			});
		}
		if (priorityTotal !== value.tasks) {
			ctx.addIssue({
				code: "custom",
				message: "priority counts must sum to tasks",
				path: ["priorities"],
			});
		}
		for (const [name, range] of [
			["titleLength", value.titleLength],
			["descriptionLength", value.descriptionLength],
		]) {
			if (name === "titleLength" && range.min < 1) {
				ctx.addIssue({
					code: "custom",
					message: "titleLength min must be at least 1",
					path: [name],
				});
			}
			if (range.min > range.max) {
				ctx.addIssue({
					code: "custom",
					message: "min must not exceed max",
					path: [name],
				});
			}
		}
		if (value.deletedTasks > value.tasks) {
			ctx.addIssue({
				code: "custom",
				message: "deletedTasks must not exceed tasks",
				path: ["deletedTasks"],
			});
		}
	});

function defaultProfile() {
	const statuses = {};
	const priorities = {};
	for (const status of STATUSES) statuses[status] = 10;
	for (const priority of PRIORITIES) priorities[priority] = 15;
	return {
		version: 1,
		tasks: 60,
		statuses,
		priorities,
		titleLength: { min: 12, max: 20 },
		descriptionLength: { min: 0, max: 0 },
		deletedTasks: 1,
	};
}

function argument(name) {
	const args = process.argv.slice(2);
	const index = args.indexOf(name);
	return index === -1 ? undefined : args[index + 1];
}

const profilePath = argument("--profile");
const profile = Profile.parse(
	profilePath === undefined
		? defaultProfile()
		: JSON.parse(readFileSync(profilePath, "utf8")),
);
const seed = Number(argument("--seed") ?? "1234");
let draws = 0;
function random(limit) {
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

	const statusPool = pool(profile.statuses);
	const priorityPool = pool(profile.priorities);
	const tasks = [];
	for (let index = 0; index < profile.tasks; index += 1) {
		const description = text(profile.descriptionLength);
		tasks.push(
			value(
				await client.callTool("tasks_create", {
					project_id: project.id,
					title: text(profile.titleLength),
					status: statusPool[random(statusPool.length)],
					priority: priorityPool[random(priorityPool.length)],
					...(description === "" ? {} : { description }),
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

	for (const index of Array.from(
		{ length: profile.deletedTasks },
		(_, i) => i,
	)) {
		value(await client.callTool("tasks_delete", { task_id: tasks[index].id }));
	}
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
	`shape: ${profile.tasks} tasks, ${profile.deletedTasks} deleted, seed ${seed}`,
);
console.log(
	"restart the dev server if it is running to pick up the new database",
);
