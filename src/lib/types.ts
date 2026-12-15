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

export type ActivityEntity = components["schemas"]["ActivityEntity"];

export const ACTIVITY_ENTITIES: readonly ActivityEntity[] = [
	"task",
	"plan",
	"document",
	"project",
	"scope",
	"tag",
] as const;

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

export type ActivitySource = components["schemas"]["ActivitySource"];

export type ActivityChange = components["schemas"]["FieldDelta"] & {
	ref_id?: string | null;
};

export type ActivityItem = Omit<
	components["schemas"]["ActivityRecord"],
	"entity" | "entity_id" | "changes"
> & { changes: ActivityChange[] };

export type ActivityLogItem = Omit<
	components["schemas"]["ActivityRecord"],
	"changes"
> & { changes: ActivityChange[] };

export type TaskRevision = components["schemas"]["Revision"];

export type Comment = components["schemas"]["Comment"];

export type TaskWithChanges = Task & { changes: ActivityChange[] };

export type TaskWithWarnings = Task & { warnings: string[] };

export type ChangedTaskWithWarnings = TaskWithChanges & { warnings: string[] };

export type EpicSummary = components["schemas"]["EpicSummary"];

export type ChildrenCounts = components["schemas"]["ChildrenCounts"];

export type TaskAttachment = components["schemas"]["Attachment"];

export type DeletedAttachment = TaskAttachment & {
	task_title?: string | null;
};

export type BackupKind = components["schemas"]["BackupKind"];

export type BackupItem = components["schemas"]["BackupFile"];

export type SnapshotInfo = components["schemas"]["SnapshotInfo"];

export type RestoreOutcome = Reply<"backups_restore">;
