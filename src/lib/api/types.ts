import type { ActivityChange, Scope, Task } from "#lib/types.ts";
import type { Body, Reply } from "./contract.ts";
import type { components } from "./schema.d.ts";

export type BatchError = components["schemas"]["Error"];

export type TaskChange = ActivityChange;

export type NewTask = Body<"tasks_create">;

export type TaskPatch = Omit<Body<"tasks_update">, "task_id" | "patch">;

export type TaskQuery = Body<"tasks_list">;

export type TaskUpdateOutcome = Reply<"tasks_update">;

export type DeleteTaskOutcome = Reply<"tasks_delete">;

export interface TasksByIds {
	items: Task[];
	missing: string[];
}

export interface AssigneeRecord {
	name: string;
	created_at: string;
	tasks: number;
}

export interface DeleteAssigneeOutcome {
	name: string;
}

export interface TagCount {
	tag: string;
	count: number;
	active: number;
}

export interface TagRecord {
	name: string;
	archived: boolean;
	created_at: string;
}

export interface TagInventoryEntry extends TagRecord {
	count: number;
	active: number;
	backlog: number;
}

export interface ScopeDeleteReport {
	scope: Scope;
	task_ids: string[];
	epic_ids: string[];
	dry_run: boolean;
}
