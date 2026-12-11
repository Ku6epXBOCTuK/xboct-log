import { expect, type APIRequestContext, type Page } from "@playwright/test";

export interface SeedTaskPatch {
	title?: string;
	description?: string;
	scope?: string;
	tags?: string[];
	priority?: string;
	status?: string;
	blockedReason?: string;
}

export interface Fixture {
	project: string;
	prefix: string;
	scope: string;
	tag: string;
	suffix: string;
	newProjectName: string;
	newProjectPrefix: string;
	created: Record<string, string>;
	rpc(
		request: APIRequestContext,
		method: string,
		params: unknown,
	): Promise<unknown>;
	notify(request: APIRequestContext, method: string): Promise<void>;
	callTool<T = Record<string, string>>(
		request: APIRequestContext,
		name: string,
		args: unknown,
	): Promise<T>;
	taskIds(page: Page): Promise<string[]>;
	init(request: APIRequestContext): Promise<void>;
	seedProject(request: APIRequestContext, name?: string): Promise<string>;
	seedTag(request: APIRequestContext): Promise<string>;
	seedTask(
		request: APIRequestContext,
		key: string,
		patch?: SeedTaskPatch,
	): Promise<string>;
	seed(request: APIRequestContext): Promise<void>;
}

export function createFixture(label: string): Fixture {
	const suffix = Date.now().toString(36).slice(-4);
	const prefix = `U${suffix.slice(-2).toUpperCase()}${label[0].toUpperCase()}`;
	const scope = "frontend";
	const tag = `ui-${suffix}-${label}`;
	const newProjectName = `UI Created ${suffix}`;
	const newProjectPrefix = `N${suffix.slice(0, 3).toUpperCase()}`;
	const created: Record<string, string> = {};

	let sessionId = "";
	let requestId = 0;

	async function rpc(
		request: APIRequestContext,
		method: string,
		params: unknown,
	): Promise<unknown> {
		const response = await request.post("/mcp", {
			headers: {
				"content-type": "application/json",
				accept: "application/json, text/event-stream",
				...(sessionId === "" ? {} : { "mcp-session-id": sessionId }),
			},
			data: { jsonrpc: "2.0", id: (requestId += 1), method, params },
		});
		const sid = response.headers()["mcp-session-id"];
		if (sid) {
			sessionId = sid;
		}
		const text = await response.text();
		const line = text
			.split(/\r?\n/)
			.find((item) => item.startsWith("data: ") && item.slice(6).trim());
		const payload = line ? JSON.parse(line.slice(6)) : JSON.parse(text);
		if (payload.error) {
			throw new Error(`${method}: ${payload.error.message}`);
		}
		return payload.result;
	}

	async function notify(
		request: APIRequestContext,
		method: string,
	): Promise<void> {
		await request.post("/mcp", {
			headers: {
				"content-type": "application/json",
				accept: "application/json, text/event-stream",
				...(sessionId === "" ? {} : { "mcp-session-id": sessionId }),
			},
			data: { jsonrpc: "2.0", method },
		});
	}

	async function callTool<T = Record<string, string>>(
		request: APIRequestContext,
		name: string,
		args: unknown,
	): Promise<T> {
		const result = (await rpc(request, "tools/call", {
			name,
			arguments: args,
		})) as {
			structuredContent?: T;
			content?: Array<{ text?: unknown }>;
		};
		if (result.structuredContent) {
			return result.structuredContent;
		}
		const content = result.content?.[0]?.text;
		if (typeof content !== "string") {
			return result as T;
		}
		try {
			return JSON.parse(content) as T;
		} catch {
			return content as T;
		}
	}

	async function taskIds(page: Page): Promise<string[]> {
		return page
			.locator("tr[data-task-id]")
			.evaluateAll((rows) =>
				rows.map((row) => row.getAttribute("data-task-id") ?? ""),
			);
	}

	async function init(request: APIRequestContext): Promise<void> {
		await rpc(request, "initialize", {
			protocolVersion: "2025-06-18",
			capabilities: {},
			clientInfo: { name: "xboct-log-e2e", version: "1" },
		});
		await notify(request, "notifications/initialized");
	}

	async function seedProject(
		request: APIRequestContext,
		name = "UI E2E",
	): Promise<string> {
		created.project = (
			await callTool<{ id: string }>(request, "projects_create", {
				name,
				prefix,
			})
		).id;
		return created.project;
	}

	async function seedTag(request: APIRequestContext): Promise<string> {
		await callTool(request, "tags_create", { name: tag });
		return tag;
	}

	async function seedTask(
		request: APIRequestContext,
		key: string,
		patch: SeedTaskPatch = {},
	): Promise<string> {
		const task = await callTool<{ id: string }>(request, "tasks_create", {
			project_id: created.project,
			title: patch.title ?? `Seeded ${key} task`,
			status: patch.status ?? "open",
			...(patch.description === undefined
				? {}
				: { description: patch.description }),
			...(patch.scope === undefined ? {} : { scope: patch.scope }),
			...(patch.tags === undefined ? {} : { tags: patch.tags }),
			...(patch.priority === undefined ? {} : { priority: patch.priority }),
			...(patch.blockedReason === undefined
				? {}
				: { blocked_reason: patch.blockedReason }),
		});
		created[key] = task.id;
		return task.id;
	}

	async function seed(request: APIRequestContext): Promise<void> {
		await init(request);
		await seedProject(request);
		await callTool(request, "scopes_create", {
			project_id: created.project,
			name: scope,
		});
		await seedTag(request);
		await seedTask(request, "open", {
			description: "A task seeded through the rest api",
			scope,
			tags: [tag],
			priority: "high",
		});
		await seedTask(request, "closeable");
		await seedTask(request, "attachable", { title: "Seeded attachment task" });
		await seedTask(request, "deletable");
		await seedTask(request, "low", { priority: "low" });
		await seedTask(request, "critical", { priority: "critical" });
		await seedTask(request, "done");
		await callTool(request, "tasks_close", {
			task_id: created.done,
			reason: "fixed",
		});
	}

	return {
		get project() {
			return created.project;
		},
		prefix,
		scope,
		tag,
		suffix,
		newProjectName,
		newProjectPrefix,
		created,
		rpc,
		notify,
		callTool,
		taskIds,
		init,
		seedProject,
		seedTag,
		seedTask,
		seed,
	};
}

export async function openPlan(page: Page, name: string): Promise<void> {
	await page.goto("/plans");
	await page
		.locator(".plan-row")
		.filter({ hasText: name })
		.locator(".plan-link")
		.click();
	await expect(page.getByRole("heading", { name, exact: true })).toBeVisible();
}

export async function createPlanWithTask(
	page: Page,
	name: string,
	taskId: string,
): Promise<void> {
	await page.goto("/plans");
	await expect(page.getByRole("heading", { name: "Plans" })).toBeVisible();
	await page.getByLabel("New plan name").fill(name);
	await page.getByRole("button", { name: "Create", exact: true }).click();
	await expect(page.getByRole("heading", { name, exact: true })).toBeVisible();

	await page.getByRole("button", { name: "Add tasks to the plan" }).click();
	await page.getByPlaceholder("Search tasks", { exact: true }).fill(taskId);
	await page.getByRole("option").filter({ hasText: taskId }).first().click();
	await page.getByRole("button", { name: "Confirm adding tasks" }).click();
	await expect(
		page.getByTestId("plan-item").filter({ hasText: taskId }),
	).toBeVisible();
}
