import type { ActivityRowItem } from "#lib/activity/rows.ts";
import type { CallContextField } from "#lib/api/enums.ts";

type ContextColumn = {
	kind: "column";
	title: string;
	value: (item: ActivityRowItem) => string | null;
};

type ContextDetail = {
	kind: "detail";
	reason: string;
};

type ContextDisplay = ContextColumn | ContextDetail;

export const CONTEXT_FIELDS = {
	source: { kind: "column", title: "Source", value: (item) => item.source },
	client: { kind: "detail", reason: "shown in the source cell" },
	actor: {
		kind: "column",
		title: "Actor",
		value: (item) => item.actor ?? null,
	},
	instance_id: { kind: "detail", reason: "internal diagnostics" },
} satisfies Record<CallContextField, ContextDisplay>;

export const CONTEXT_COLUMNS = (
	Object.keys(CONTEXT_FIELDS) as CallContextField[]
)
	.map((field) => ({ field, display: CONTEXT_FIELDS[field] }))
	.filter(
		(entry): entry is { field: CallContextField; display: ContextColumn } =>
			entry.display.kind === "column",
	);
