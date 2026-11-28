import {
	CLOSED_REASONS,
	ESTIMATES,
	PRIORITIES,
	STATUSES,
} from "./api/enums.ts";

export {
	CLOSED_REASONS,
	ESTIMATES,
	PRIORITIES,
	STATUSES,
} from "./api/enums.ts";

export type Status = (typeof STATUSES)[number];

export const STATUS_RANK: Record<Status, number> = {
	backlog: 0,
	open: 1,
	"in-progress": 2,
	blocked: 3,
	done: 4,
	cancelled: 5,
};

export const CLOSED_STATUSES: readonly Status[] = ["done", "cancelled"];

export const ACTIVE_STATUSES: readonly Status[] = [
	"open",
	"in-progress",
	"blocked",
];

export const DEFAULT_STATUSES: readonly Status[] = [
	"backlog",
	...ACTIVE_STATUSES,
];

export type ClosedReason = (typeof CLOSED_REASONS)[number];

export const STATUS_BY_REASON: Record<ClosedReason, Status> = {
	fixed: "done",
	wontfix: "cancelled",
	obsolete: "cancelled",
	duplicate: "cancelled",
	"not-reproduced": "cancelled",
};

export type Priority = (typeof PRIORITIES)[number];

export const PRIORITY_RANK: Record<Priority, number> = {
	critical: 0,
	high: 1,
	medium: 2,
	low: 3,
};

export type Estimate = (typeof ESTIMATES)[number];

export const BLOCKED_REASON_MAX_LENGTH = 200;

export const INBOX_PROJECT_ID = "inbox";
export const INBOX_PROJECT_PREFIX = "INB";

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
	"comments",
] as const;

export type Entity = (typeof ENTITIES)[number];

export const CLIENT_HEADER = "x-xboct-client";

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
