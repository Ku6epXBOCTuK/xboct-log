import { z } from "zod";

export const PROFILE_VERSION = 2;

export const ShapeFact = z.discriminatedUnion("kind", [
	z.object({
		kind: z.literal("rows"),
		table: z.string(),
		count: z.number().int().nonnegative(),
	}),
	z.object({
		kind: z.literal("deleted"),
		table: z.string(),
		count: z.number().int().nonnegative(),
	}),
	z.object({
		kind: z.literal("nulls"),
		table: z.string(),
		column: z.string(),
		count: z.number().int().nonnegative(),
	}),
	z.object({
		kind: z.literal("length"),
		table: z.string(),
		column: z.string(),
		max: z.number().int().nullable(),
		count: z.number().int().nonnegative(),
	}),
	z.object({
		kind: z.literal("value"),
		table: z.string(),
		column: z.string(),
		value: z.string(),
		count: z.number().int().nonnegative(),
	}),
	z.object({
		kind: z.literal("domain"),
		table: z.string(),
		column: z.string(),
		values: z.array(z.string()),
	}),
	z.object({
		kind: z.literal("buckets"),
		table: z.string(),
		column: z.string(),
		upper_bounds: z.array(z.number().int().nullable()),
	}),
	z.object({
		kind: z.literal("relation"),
		name: z.string(),
		count: z.number().int().nonnegative(),
	}),
]);

export const Shape = z.object({
	version: z.literal(1),
	min_group: z.number().int().positive(),
	facts: z.array(ShapeFact),
});

const Count = z.number().int().nonnegative();
const Limited = (min, max) => z.number().int().min(min).max(max);
const LengthRange = z.object({
	min: Limited(0, 10_000),
	max: Limited(0, 10_000),
});

export const Profile = z
	.object({
		version: z.literal(PROFILE_VERSION),
		rows: z.object({
			projects: Limited(2, 500),
			scopes: Limited(0, 500),
			tags: Limited(0, 500),
			tasks: Limited(2, 10_000),
			documents: Limited(0, 500),
			plans: Limited(0, 500),
			comments: Limited(0, 2_000),
			attachments: Limited(0, 500),
		}),
		deleted: z.object({
			tasks: Count,
			documents: Count,
			plans: Count,
			attachments: Count,
		}),
		statuses: z.record(z.string(), Count),
		priorities: z.record(z.string(), Count),
		documentKinds: z.record(z.string(), Count),
		planStatuses: z.record(z.string(), Count),
		lengths: z.object({
			title: LengthRange,
			description: LengthRange,
			documentBody: LengthRange,
		}),
		nulls: z.object({ description: Count }),
		relations: z.object({
			epics: Count,
			blockers: Count,
			taskTags: Count,
			planItems: Count,
			planDocuments: Count,
			comments: Count,
			attachments: Count,
		}),
	})
	.strict()
	.superRefine((value, ctx) => {
		const issue = (path, message) =>
			ctx.addIssue({ code: "custom", path: [path], message });
		for (const [name, counts] of [
			["statuses", value.statuses],
			["priorities", value.priorities],
		]) {
			const sum = Object.values(counts).reduce(
				(total, count) => total + count,
				0,
			);
			if (sum !== value.rows.tasks)
				issue(name, `${name} must sum to rows.tasks`);
		}
		for (const [name, counts, total] of [
			["documentKinds", value.documentKinds, value.rows.documents],
			["planStatuses", value.planStatuses, value.rows.plans],
		]) {
			const sum = Object.values(counts).reduce((acc, count) => acc + count, 0);
			if (sum !== total) issue(name, `${name} must sum to its row count`);
		}
		for (const [name, range] of Object.entries(value.lengths)) {
			if (range.min > range.max) issue(name, "min must not exceed max");
		}
		if (value.lengths.title.min < 1)
			issue("lengths", "title min must be at least 1");
		if (value.deleted.tasks >= value.rows.tasks)
			issue("deleted", "deleted tasks leave no live task");
		if (value.deleted.documents > value.rows.documents)
			issue("deleted", "deleted documents exceed rows");
		if (value.deleted.plans > value.rows.plans)
			issue("deleted", "deleted plans exceed rows");
		if (value.deleted.attachments > value.rows.attachments)
			issue("deleted", "deleted attachments exceed rows");
		const { relations, rows } = value;
		if (relations.epics >= rows.tasks)
			issue("relations", "epics need a child task");
		if (relations.blockers >= rows.tasks)
			issue("relations", "blockers need two tasks");
		if (relations.taskTags > rows.tasks * rows.tags)
			issue("relations", "taskTags exceed capacity");
		if (relations.planItems > rows.tasks * rows.plans)
			issue("relations", "planItems exceed capacity");
		if (relations.planDocuments > rows.documents * rows.plans)
			issue("relations", "planDocuments exceed capacity");
		if (relations.comments > rows.comments)
			issue("relations", "comments exceed rows");
		if (relations.attachments > rows.attachments)
			issue("relations", "attachments exceed rows");
		if (value.nulls.description > rows.tasks)
			issue("nulls", "nulls exceed rows.tasks");
	});

const cap = (value, min, max) =>
	Math.min(max, Math.max(min, Number(value) || 0));

function rowsOf(shape, table) {
	return (
		shape.facts.find((fact) => fact.kind === "rows" && fact.table === table)
			?.count ?? 0
	);
}

function deletedOf(shape, table) {
	return (
		shape.facts.find((fact) => fact.kind === "deleted" && fact.table === table)
			?.count ?? 0
	);
}

function relationOf(shape, name) {
	return (
		shape.facts.find((fact) => fact.kind === "relation" && fact.name === name)
			?.count ?? 0
	);
}

function frequencies(shape, table, column) {
	const counts = {};
	for (const fact of shape.facts) {
		if (
			fact.kind === "value" &&
			fact.table === table &&
			fact.column === column
		) {
			counts[fact.value] = fact.count;
		}
	}
	return counts;
}

function domainOf(shape, table, column) {
	return (
		shape.facts.find(
			(fact) =>
				fact.kind === "domain" &&
				fact.table === table &&
				fact.column === column,
		)?.values ?? []
	);
}

function normalize(counts, domain, total) {
	const keys = domain.length > 0 ? domain : Object.keys(counts);
	const entries = keys
		.map((key) => [key, Math.max(0, Number(counts[key]) || 0)])
		.filter(([, count]) => count > 0);
	const sum = entries.reduce((acc, [, count]) => acc + count, 0);
	if (sum === 0) {
		if (total === 0 || keys.length === 0) {
			return Object.fromEntries(keys.map((key) => [key, 0]));
		}
		const base = Math.floor(total / keys.length);
		const left = total - base * keys.length;
		return Object.fromEntries(
			keys.map((key, index) => [key, base + (index < left ? 1 : 0)]),
		);
	}
	const scaled = entries
		.map(([key, count]) => {
			const exact = (count * total) / sum;
			const floor = Math.floor(exact);
			return { key, floor, remainder: exact - floor };
		})
		.sort(
			(left, right) =>
				right.remainder - left.remainder || left.key.localeCompare(right.key),
		);
	let left = total - scaled.reduce((acc, entry) => acc + entry.floor, 0);
	const result = Object.fromEntries(keys.map((key) => [key, 0]));
	for (const entry of scaled) {
		result[entry.key] = entry.floor + (left > 0 ? 1 : 0);
		if (left > 0) left -= 1;
	}
	return result;
}

function lengthOf(shape, table, column, fallback) {
	const buckets = shape.facts.find(
		(fact) =>
			fact.kind === "buckets" && fact.table === table && fact.column === column,
	)?.upper_bounds ?? [20, 100, 500, null];
	const counts = shape.facts.filter(
		(fact) =>
			fact.kind === "length" && fact.table === table && fact.column === column,
	);
	if (counts.length === 0) return { ...fallback };
	const lower = (max) => {
		const index = buckets.findIndex((bound) => bound === max);
		return index <= 0 ? 0 : fallback.min;
	};
	const last = counts[counts.length - 1];
	return {
		min: Math.max(fallback.min, lower(counts[0].max)),
		max: Math.min(fallback.max, last.max ?? fallback.max),
	};
}

export function fromShape(input) {
	const shape = Shape.parse(input);
	const rows = {
		projects: cap(rowsOf(shape, "projects") - 1, 2, 500),
		scopes: cap(rowsOf(shape, "scopes"), 0, 500),
		tags: cap(rowsOf(shape, "tags"), 0, 500),
		tasks: cap(rowsOf(shape, "tasks"), 2, 10_000),
		documents: cap(rowsOf(shape, "documents"), 0, 500),
		plans: cap(rowsOf(shape, "plans"), 0, 500),
		comments: cap(rowsOf(shape, "task_comments"), 0, 2_000),
		attachments: cap(rowsOf(shape, "task_attachments"), 0, 500),
	};
	const deleted = {
		tasks: Math.min(rows.tasks, deletedOf(shape, "tasks")),
		documents: Math.min(rows.documents, deletedOf(shape, "documents")),
		plans: Math.min(rows.plans, deletedOf(shape, "plans")),
		attachments: Math.min(
			rows.attachments,
			deletedOf(shape, "task_attachments"),
		),
	};
	const relations = {
		epics: Math.min(rows.tasks - 1, relationOf(shape, "tasks.is_epic")),
		blockers: Math.min(rows.tasks - 1, relationOf(shape, "task_links")),
		taskTags: Math.min(rows.tasks * rows.tags, relationOf(shape, "task_tags")),
		planItems: Math.min(
			rows.tasks * rows.plans,
			relationOf(shape, "plan_positions"),
		),
		planDocuments: Math.min(
			rows.documents * rows.plans,
			relationOf(shape, "plan_documents"),
		),
		comments: Math.min(rows.comments, relationOf(shape, "task_comments")),
		attachments: Math.min(
			rows.attachments,
			relationOf(shape, "task_attachments"),
		),
	};
	return Profile.parse({
		version: PROFILE_VERSION,
		rows,
		deleted,
		statuses: normalize(
			frequencies(shape, "tasks", "status"),
			domainOf(shape, "tasks", "status"),
			rows.tasks,
		),
		priorities: normalize(
			frequencies(shape, "tasks", "priority"),
			domainOf(shape, "tasks", "priority"),
			rows.tasks,
		),
		documentKinds: normalize(
			frequencies(shape, "documents", "kind"),
			domainOf(shape, "documents", "kind"),
			rows.documents,
		),
		planStatuses: normalize(
			frequencies(shape, "plans", "status"),
			domainOf(shape, "plans", "status"),
			rows.plans,
		),
		lengths: {
			title: lengthOf(shape, "tasks", "title", { min: 1, max: 80 }),
			description: lengthOf(shape, "tasks", "description", {
				min: 0,
				max: 4_000,
			}),
			documentBody: lengthOf(shape, "documents", "body", {
				min: 0,
				max: 4_000,
			}),
		},
		nulls: {
			description: Math.min(
				rows.tasks,
				shape.facts.find(
					(fact) =>
						fact.kind === "nulls" &&
						fact.table === "tasks" &&
						fact.column === "description",
				)?.count ?? 0,
			),
		},
		relations,
	});
}

export function readProfile(path) {
	return Profile.parse(JSON.parse(path));
}

export function formatProfile(profile) {
	return `${JSON.stringify(Profile.parse(profile), null, "\t")}\n`;
}
