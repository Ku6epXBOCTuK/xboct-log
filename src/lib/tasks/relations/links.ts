export type LinkField =
	| "relates_to"
	| "duplicates"
	| "duplicated_by"
	| "blocked_by"
	| "blocks";

export const LINK_FIELDS = [
	"blocked_by",
	"blocks",
	"relates_to",
	"duplicates",
	"duplicated_by",
] as const satisfies readonly LinkField[];

export type TaskLinkDraft = Record<LinkField, string[]>;

export function linkLabel(field: LinkField, target: string): string {
	return `${field.replaceAll("_", " ")} ${target}`;
}

export function emptyLinkDraft(): TaskLinkDraft {
	return {
		blocked_by: [],
		blocks: [],
		relates_to: [],
		duplicates: [],
		duplicated_by: [],
	};
}

export function hasLinks(draft: TaskLinkDraft): boolean {
	return Object.values(draft).some((ids) => ids.length > 0);
}
