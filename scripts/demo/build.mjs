import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
	cpSync,
	existsSync,
	mkdirSync,
	mkdtempSync,
	readdirSync,
	readFileSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { backup, DatabaseSync } from "node:sqlite";
import {
	ensureBinary,
	McpClient,
	startServer,
	stopServer,
	waitForHealth,
} from "../e2e/lib/mcp.mjs";
import { workspaceVersion } from "../version.mjs";
import {
	DEMO_ACCOUNT,
	DEMO_ASSIGNEES,
	DEMO_PLANS,
	DEMO_PROJECTS,
	DEMO_TAGS,
} from "./content.mjs";

const ROOT = join(import.meta.dirname, "..", "..");

function argument(name) {
	const index = process.argv.indexOf(name);
	return index === -1 ? undefined : process.argv[index + 1];
}

const version = workspaceVersion().package;
const out =
	argument("--out") ??
	join(ROOT, "dist", `xboct-log-demo-data-${version}.tar.gz`);
const port = Number(
	argument("--port") ?? process.env.DEMO_BUILD_PORT ?? "47284",
);

function binaryPath() {
	const metadata = JSON.parse(
		execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], {
			cwd: ROOT,
			encoding: "utf8",
		}),
	);
	return join(
		metadata.target_directory,
		"debug",
		process.platform === "win32" ? "xboct-log.exe" : "xboct-log",
	);
}

function value(result) {
	if (result.isError === true) {
		throw new Error(JSON.stringify(result));
	}
	return result.structuredContent;
}

function cli(binary, args, input) {
	return execFileSync(binary, args, {
		cwd: ROOT,
		encoding: "utf8",
		env: {
			...process.env,
			XBOCT_LOG_PASSWORD_MIN_LENGTH: String(DEMO_ACCOUNT.password.length),
		},
		...(input === undefined ? {} : { input }),
	});
}

function taskRef(project, task) {
	return `${project}/${task}`;
}

async function seed(client) {
	async function call(name, args) {
		return value(await client.callTool(name, args));
	}

	for (const name of DEMO_ASSIGNEES) await call("assignees_create", { name });
	for (const name of DEMO_TAGS) await call("tags_create", { name });

	const projects = new Map();
	const epics = new Map();
	const tasks = new Map();
	const documents = new Map();
	const entries = [];

	for (const spec of DEMO_PROJECTS) {
		const project = await call("projects_create", {
			name: spec.name,
			prefix: spec.prefix,
			...(spec.repo === undefined ? {} : { repo: spec.repo }),
		});
		projects.set(spec.key, project);
		for (const scope of spec.scopes) {
			await call("scopes_create", { project_id: project.id, name: scope });
		}
		for (const epic of spec.epics) {
			const created = await call("tasks_create", {
				project_id: project.id,
				title: epic.title,
				description: epic.description,
				status: epic.status,
				priority: epic.priority,
				is_epic: true,
				estimate: epic.estimate,
				assignee: epic.assignee,
			});
			epics.set(taskRef(spec.key, epic.key), created);
		}
		for (const task of spec.tasks) {
			const created = await call("tasks_create", {
				project_id: project.id,
				title: task.title,
				description: task.description,
				status:
					task.blocked_by !== undefined && task.blocked_by.length > 0
						? "open"
						: task.status,
				priority: task.priority,
				estimate: task.estimate,
				assignee: task.assignee,
				scope: task.scope,
				...(task.epic === undefined
					? {}
					: { epic_id: epics.get(taskRef(spec.key, task.epic)).id }),
				...(task.tags === undefined ? {} : { tags: task.tags }),
				...(task.due_at === undefined ? {} : { due_at: task.due_at }),
			});
			tasks.set(taskRef(spec.key, task.key), created);
			entries.push({ project: spec.key, task });
		}
		for (const document of spec.documents) {
			const created = await call("documents_create", {
				project_id: project.id,
				kind: document.kind,
				title: document.title,
				body: document.body,
				...(document.source_file === undefined
					? {}
					: { source_file: document.source_file }),
			});
			if (document.status !== "draft") {
				await call("documents_update", {
					document_id: created.id,
					status: document.status,
				});
			}
			documents.set(taskRef(spec.key, document.key), created);
		}
	}

	for (const entry of entries) {
		const task = entry.task;
		const id = tasks.get(taskRef(entry.project, task.key)).id;
		for (const blocker of task.blocked_by ?? []) {
			await call("tasks_add_blocker", {
				task_id: id,
				blocked_by: tasks.get(blocker).id,
			});
		}
	}
	const relations = new Set();
	for (const entry of entries) {
		const task = entry.task;
		const id = tasks.get(taskRef(entry.project, task.key)).id;
		for (const target of task.relates_to ?? []) {
			const pair = [taskRef(entry.project, task.key), target].sort().join("|");
			if (relations.has(pair)) continue;
			relations.add(pair);
			await call("tasks_add_link", {
				task_id: id,
				target: tasks.get(target).id,
				link_type: "relates_to",
			});
		}
		for (const body of task.comments ?? []) {
			await call("tasks_comments_add", { task_id: id, body });
		}
		for (const attachment of task.attachments ?? []) {
			await call("attachments_add", {
				task_id: id,
				filename: attachment.filename,
				content_base64: Buffer.from(attachment.content, "utf8").toString(
					"base64",
				),
			});
		}
		if (task.deleted === true) {
			await call("tasks_delete", { task_id: id });
		}
	}

	for (const plan of DEMO_PLANS) {
		const created = await call("plans_create", {
			name: plan.name,
			description: plan.description,
			status: plan.status,
		});
		await call("plans_items_add", {
			plan_id: created.id,
			task_ids: plan.tasks.map((ref) => tasks.get(ref).id),
		});
		for (const document of plan.documents) {
			await call("plans_documents_link", {
				plan_id: created.id,
				document_id: documents.get(document).id,
			});
		}
		for (const note of plan.notes) {
			await call("plans_notes_add", {
				plan_id: created.id,
				task_id: tasks.get(note.task).id,
				body: note.body,
			});
		}
	}

	for (const spec of DEMO_PROJECTS) {
		if (spec.archived !== true) continue;
		await call("projects_update", {
			project_id: projects.get(spec.key).id,
			patch: { archived: true },
		});
	}

	return { projects, tasks, documents };
}

async function copyDatabase(source, target) {
	const db = new DatabaseSync(source, { readOnly: true });
	try {
		await backup(db, target);
	} finally {
		db.close();
	}
}

async function packSnapshot(dataDir, projects, outPath) {
	const stage = mkdtempSync(join(tmpdir(), "xboct-log-demo-snapshot-"));
	try {
		await copyDatabase(
			join(dataDir, "xboct-log.db"),
			join(stage, "xboct-log.db"),
		);
		await copyDatabase(join(dataDir, "auth.db"), join(stage, "auth.db"));
		mkdirSync(join(stage, "media"), { recursive: true });
		const media = join(dataDir, "media");
		if (existsSync(media)) {
			cpSync(media, join(stage, "media"), { recursive: true });
		}
		mkdirSync(dirname(outPath), { recursive: true });
		rmSync(outPath, { force: true });
		execFileSync(
			"tar",
			["-czf", outPath, "-C", stage, "xboct-log.db", "auth.db", "media"],
			{ cwd: ROOT, stdio: "inherit" },
		);
		const digest = createHash("sha256")
			.update(readFileSync(outPath))
			.digest("hex");
		writeFileSync(
			`${outPath}.sha256`,
			`${digest}  ${basename(outPath)}\n`,
			"ascii",
		);
		return {
			projects: projects.size,
			files: readdirSync(join(stage, "media")).length,
		};
	} finally {
		rmSync(stage, { recursive: true, force: true });
	}
}

ensureBinary();
const binary = binaryPath();
const dataDir = mkdtempSync(join(tmpdir(), "xboct-log-demo-"));
let server;
try {
	server = startServer({
		port,
		dataDir,
		env: {
			XBOCT_LOG_BACKUP_DISABLED: "1",
			XBOCT_LOG_ACTIVITY_KEEP_DAYS: "3650",
			XBOCT_LOG_REQUEST_LOG_KEEP_DAYS: "3650",
			XBOCT_LOG_PASSWORD_MIN_LENGTH: String(DEMO_ACCOUNT.password.length),
		},
	});
	await waitForHealth(server.base);
	const client = new McpClient(server.base);
	await client.initialize();
	const seeded = await seed(client);
	await stopServer(server, { keep: true });
	server = undefined;

	cli(
		binary,
		["user", "add", DEMO_ACCOUNT.username, "--data", dataDir],
		`${DEMO_ACCOUNT.password}\n`,
	);
	for (const project of seeded.projects.values()) {
		cli(binary, [
			"user",
			"grant",
			DEMO_ACCOUNT.username,
			project.id,
			"write",
			"--data",
			dataDir,
		]);
	}
	const packed = await packSnapshot(dataDir, seeded.projects, out);
	console.log(`demo data: ${out}`);
	console.log(`checksum: ${out}.sha256`);
	console.log(
		`content: ${packed.projects} projects, ${seeded.tasks.size} tasks, ${seeded.documents.size} documents, ${DEMO_PLANS.length} plans, ${DEMO_TAGS.length} tags`,
	);
	console.log(
		`login: ${DEMO_ACCOUNT.username} / ${DEMO_ACCOUNT.password} (member with write access)`,
	);
} finally {
	if (server !== undefined) await stopServer(server, { keep: true });
	rmSync(dataDir, { recursive: true, force: true });
}
