import { describe, expect, it } from "vitest";
import {
	DEMO_ASSIGNEES,
	DEMO_PLANS,
	DEMO_PROJECTS,
	DEMO_TAGS,
} from "./content.mjs";

const TASK_REF = /^[a-z]+\/[a-z0-9-]+$/;
const DOC_REF = /^[a-z]+\/[a-z0-9-]+$/;
const STATUSES = [
	"backlog",
	"open",
	"in-progress",
	"blocked",
	"done",
	"cancelled",
];
const PRIORITIES = ["low", "medium", "high", "critical"];
const KINDS = [
	"adr",
	"prd",
	"architecture",
	"research",
	"workflow",
	"guide",
	"spec",
];
const PLAN_STATUSES = ["backlog", "active", "done", "cancelled"];

function indexes() {
	const tasks = new Map();
	const documents = new Map();
	const epics = new Map();
	for (const project of DEMO_PROJECTS) {
		for (const epic of project.epics) {
			epics.set(`${project.key}/${epic.key}`, epic);
		}
		for (const task of project.tasks) {
			tasks.set(`${project.key}/${task.key}`, {
				...task,
				project: project.key,
			});
		}
		for (const document of project.documents) {
			documents.set(`${project.key}/${document.key}`, document);
		}
	}
	return { tasks, documents, epics };
}

function checkAcyclic(tasks, blockersByRef) {
	const visiting = new Set();
	const visited = new Set();
	function visit(ref) {
		if (visited.has(ref)) return;
		if (visiting.has(ref)) {
			throw new Error(`blocker cycle at ${ref}`);
		}
		visiting.add(ref);
		for (const blocker of blockersByRef.get(ref) ?? []) visit(blocker);
		visiting.delete(ref);
		visited.add(ref);
	}
	for (const ref of tasks.keys()) visit(ref);
}

describe("demo content", () => {
	it("keeps unique project, task and document references", () => {
		const prefixes = new Set();
		const projectKeys = new Set();
		const { tasks, documents, epics } = indexes();
		const taskCount = DEMO_PROJECTS.reduce(
			(sum, project) => sum + project.tasks.length,
			0,
		);
		const documentCount = DEMO_PROJECTS.reduce(
			(sum, project) => sum + project.documents.length,
			0,
		);
		expect(projectKeys.size).toBe(0);
		for (const project of DEMO_PROJECTS) {
			expect(projectKeys.has(project.key)).toBe(false);
			projectKeys.add(project.key);
			expect(prefixes.has(project.prefix)).toBe(false);
			prefixes.add(project.prefix);
			expect(new Set(project.scopes).size).toBe(project.scopes.length);
			expect(new Set(project.epics.map((epic) => epic.key)).size).toBe(
				project.epics.length,
			);
			expect(new Set(project.tasks.map((task) => task.key)).size).toBe(
				project.tasks.length,
			);
			expect(new Set(project.documents.map((doc) => doc.key)).size).toBe(
				project.documents.length,
			);
		}
		expect(tasks.size).toBe(taskCount);
		expect(documents.size).toBe(documentCount);
		expect(epics.size).toBe(
			DEMO_PROJECTS.reduce((sum, project) => sum + project.epics.length, 0),
		);
		expect(DEMO_PROJECTS.length).toBeGreaterThanOrEqual(4);
		expect(tasks.size).toBeGreaterThanOrEqual(40);
		expect(documents.size).toBeGreaterThanOrEqual(15);
		expect(DEMO_PLANS.length).toBeGreaterThanOrEqual(4);
	});

	it("references only declared dictionaries, scopes and epics", () => {
		const tags = new Set(DEMO_TAGS);
		const assignees = new Set(DEMO_ASSIGNEES);
		const { tasks, epics } = indexes();
		for (const project of DEMO_PROJECTS) {
			const scopes = new Set(project.scopes);
			for (const epic of project.epics) {
				expect(STATUSES).toContain(epic.status);
				expect(PRIORITIES).toContain(epic.priority);
				expect(assignees.has(epic.assignee)).toBe(true);
			}
			for (const task of project.tasks) {
				expect(STATUSES).toContain(task.status);
				expect(PRIORITIES).toContain(task.priority);
				expect(["S", "M", "L", "XL"]).toContain(task.estimate);
				expect(assignees.has(task.assignee)).toBe(true);
				expect(scopes.has(task.scope)).toBe(true);
				if (task.epic !== undefined) {
					expect(epics.has(`${project.key}/${task.epic}`)).toBe(true);
				}
				for (const tag of task.tags ?? []) expect(tags.has(tag)).toBe(true);
				for (const ref of task.blocked_by ?? []) {
					expect(TASK_REF.test(ref)).toBe(true);
					expect(tasks.has(ref)).toBe(true);
					expect(ref).not.toBe(`${project.key}/${task.key}`);
				}
				for (const ref of task.relates_to ?? []) {
					expect(TASK_REF.test(ref)).toBe(true);
					expect(tasks.has(ref)).toBe(true);
				}
			}
			for (const document of project.documents) {
				expect(KINDS).toContain(document.kind);
				expect(["draft", "accepted", "superseded", "archived"]).toContain(
					document.status,
				);
				expect(document.body.length).toBeGreaterThan(100);
			}
		}
	});

	it("blocks only with open blockers and keeps the graph acyclic", () => {
		const { tasks } = indexes();
		const blockers = new Map();
		for (const [ref, task] of tasks) {
			blockers.set(ref, task.blocked_by ?? []);
			for (const blockerRef of task.blocked_by ?? []) {
				const blocker = tasks.get(blockerRef);
				expect(blocker).toBeDefined();
				expect(["done", "cancelled"]).not.toContain(blocker.status);
			}
		}
		expect(() => checkAcyclic(tasks, blockers)).not.toThrow();
	});

	it("references existing tasks and documents from plans in a valid order", () => {
		const { tasks, documents } = indexes();
		const planStatuses = new Set(DEMO_PLANS.map((plan) => plan.status));
		expect(planStatuses).toEqual(new Set(PLAN_STATUSES));
		for (const plan of DEMO_PLANS) {
			expect(plan.description.length).toBeGreaterThan(0);
			const positions = new Map();
			for (const ref of plan.tasks) {
				expect(TASK_REF.test(ref)).toBe(true);
				expect(tasks.has(ref)).toBe(true);
				positions.set(ref, positions.size);
			}
			expect(positions.size).toBe(plan.tasks.length);
			for (const [ref, position] of positions) {
				for (const blockerRef of tasks.get(ref).blocked_by ?? []) {
					if (positions.has(blockerRef)) {
						expect(position).toBeGreaterThan(positions.get(blockerRef));
					}
				}
			}
			for (const ref of plan.documents) {
				expect(DOC_REF.test(ref)).toBe(true);
				expect(documents.has(ref)).toBe(true);
			}
			for (const note of plan.notes) {
				expect(positions.has(note.task)).toBe(true);
				expect(note.body.length).toBeGreaterThan(0);
			}
		}
	});
});
