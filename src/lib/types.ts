import {
	CLOSED_REASONS,
	ESTIMATES,
	ACTIVE_STATUSES as GENERATED_ACTIVE_STATUSES,
	BLOCKED_REASON_MAX_LENGTH as GENERATED_BLOCKED_REASON_MAX_LENGTH,
	CLIENT_HEADER as GENERATED_CLIENT_HEADER,
	CLOSED_STATUSES as GENERATED_CLOSED_STATUSES,
	DEFAULT_STATUSES as GENERATED_DEFAULT_STATUSES,
	PRIORITY_RANK as GENERATED_PRIORITY_RANK,
	RESERVED_PROJECT_PREFIXES as GENERATED_RESERVED_PROJECT_PREFIXES,
	STATUS_BY_REASON as GENERATED_STATUS_BY_REASON,
	STATUS_RANK as GENERATED_STATUS_RANK,
	PRIORITIES,
	STATUSES,
} from "./api/enums.ts";

export { INBOX_PROJECT_ID, INBOX_PROJECT_PREFIX } from "./api/enums.ts";
export { CLOSED_REASONS, ESTIMATES, PRIORITIES, STATUSES };

export type Status = (typeof STATUSES)[number];
export type ClosedReason = (typeof CLOSED_REASONS)[number];
export type Priority = (typeof PRIORITIES)[number];
export type Estimate = (typeof ESTIMATES)[number];

export const ACTIVE_STATUSES: readonly Status[] = GENERATED_ACTIVE_STATUSES;
export const CLOSED_STATUSES: readonly Status[] = GENERATED_CLOSED_STATUSES;
export const DEFAULT_STATUSES: readonly Status[] = GENERATED_DEFAULT_STATUSES;
export const STATUS_RANK: Record<Status, number> = GENERATED_STATUS_RANK;
export const PRIORITY_RANK: Record<Priority, number> = GENERATED_PRIORITY_RANK;
export const STATUS_BY_REASON: Record<ClosedReason, Status> =
	GENERATED_STATUS_BY_REASON;
export const RESERVED_PROJECT_PREFIXES: readonly string[] =
	GENERATED_RESERVED_PROJECT_PREFIXES;
export const BLOCKED_REASON_MAX_LENGTH: number =
	GENERATED_BLOCKED_REASON_MAX_LENGTH;
export const CLIENT_HEADER: string = GENERATED_CLIENT_HEADER;

import type { Reply } from "./api/contract.ts";
import type { components } from "./api/schema.d.ts";

export type Task = components["schemas"]["Task"];

export type Project = Reply<"projects_create"> & {
	task_counts?: components["schemas"]["ProjectWithCounts"]["task_counts"];
	epic_counts?: components["schemas"]["ProjectWithCounts"]["epic_counts"];
	scope_counts?: components["schemas"]["ScopeCount"][];
};

export type ProjectFilter = string | null;

export type Scope = components["schemas"]["Scope"] & {
	task_count?: number;
	tasks_total?: number;
	epics_count?: number;
};

export const ACTIVITY_ENTITIES = [
	"task",
	"plan",
	"document",
	"project",
	"scope",
	"tag",
] as const;

export type ActivityEntity = (typeof ACTIVITY_ENTITIES)[number];

export const ENTITIES = [
	"tasks",
	"plans",
	"documents",
	"projects",
	"scopes",
	"tags",
	"assignees",
	"comments",
] as const;

export type Entity = (typeof ENTITIES)[number];

export type ActivitySource = "ui" | "mcp" | "cli";

export type ActivityChange = components["schemas"]["Change"] & {
	ref_id?: string | null;
};

export interface ActivityItem {
	ts: string;
	source: string;
	client?: string | null;
	op: string;
	fields: string[];
	changes: ActivityChange[];
}

export interface ActivityLogItem extends ActivityItem {
	entity: string;
	entity_id: string;
}

export interface TaskRevision {
	id: number;
	task_id: string;
	field: string;
	ref_id?: string | null;
	body: string;
	created_at: string;
}

export type Comment = components["schemas"]["Comment"];

export interface TaskWithChanges extends Task {
	changes: ActivityChange[];
}

export interface TaskWithWarnings extends Task {
	warnings: string[];
}

export interface ChangedTaskWithWarnings extends TaskWithChanges {
	warnings: string[];
}

export type EpicSummary = components["schemas"]["EpicSummary"];

export type TaskAttachment = components["schemas"]["Attachment"];

export type DeletedAttachment = TaskAttachment & {
	task_title?: string | null;
};

export type BackupKind = "auto" | "daily" | "weekly" | "manual";

export interface BackupItem {
	kind: BackupKind;
	name: string;
	path: string;
	size: number;
	mtime: string;
}

export interface SnapshotInfo {
	projects: number;
	tasks: number;
}

export interface RestoreOutcome {
	snapshot: SnapshotInfo;
	safetyPath: string;
}
