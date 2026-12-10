import type { ActivityChange } from "#lib/types.ts";
import type { Body, Reply } from "./contract.ts";
import type { components } from "./schema.d.ts";

export type BatchError = components["schemas"]["Error"];

export type TaskChange = ActivityChange;

export type NewTask = Body<"tasks_create">;

export type TaskPatch = Omit<Body<"tasks_update">, "task_id" | "patch">;

export type TaskQuery = Body<"tasks_list">;

export type TaskUpdateOutcome = Reply<"tasks_update">;

export type DeleteTaskOutcome = Reply<"tasks_delete">;

export type TasksByIds = Reply<"tasks_get_many">;

export type AssigneeRecord = components["schemas"]["AssigneeRecord"];

export type DeleteAssigneeOutcome = Reply<"assignees_delete">;

export type TagCount = components["schemas"]["TagCount"];

export type TagRecord = Reply<"tags_create">;

export type TagInventoryEntry = components["schemas"]["TagInventoryEntry"];

export type ScopeDeleteReport = Reply<"scopes_delete">;
