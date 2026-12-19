import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../..", import.meta.url)).replace(
	/[\\/]$/,
	"",
);
const scratch = join(root, ".tmp", "contract");
const target = join(scratch, "target");
const openapi = join(scratch, "openapi.json");
const types = join(root, "src", "lib", "api", "schema.d.ts");
const enums = join(root, "src", "lib", "api", "enums.ts");

mkdirSync(scratch, { recursive: true });
execFileSync(
	"cargo",
	[
		"run",
		"--target-dir",
		target,
		"--quiet",
		"--locked",
		"-p",
		"xboct-log-cli",
		"--",
		"--openapi",
		openapi,
	],
	{ cwd: root, stdio: ["ignore", "inherit", "inherit"] },
);
const cli = join(root, "node_modules", "openapi-typescript", "bin", "cli.js");
execFileSync(process.execPath, [cli, openapi, "-o", types], {
	cwd: root,
	stdio: ["ignore", "inherit", "inherit"],
});

const document = JSON.parse(readFileSync(openapi, "utf8"));
const schemas = document.components.schemas;
const constants = document["x-xboct-constants"];
if (!constants || typeof constants !== "object") {
	throw new Error("openapi.json: x-xboct-constants is missing");
}

const conflictReasons = schemas.ConflictReason?.enum;
if (!Array.isArray(conflictReasons)) {
	throw new Error(
		"openapi.json: components.schemas.ConflictReason.enum is missing",
	);
}
const publishedConflictReasons = Object.values(constants.conflictReasons ?? {});
if (
	publishedConflictReasons.length !== conflictReasons.length ||
	publishedConflictReasons.some(
		(value, index) => value !== conflictReasons[index],
	)
) {
	throw new Error(
		"openapi.json: conflict reason constants disagree with ConflictReason.enum",
	);
}

const contextFields = constants.contextFields;
if (!Array.isArray(contextFields) || contextFields.length === 0) {
	throw new Error("openapi.json: x-xboct-constants.contextFields is missing");
}
for (const schema of ["ActivityRecord", "RequestLogRecord"]) {
	const properties = schemas[schema]?.properties;
	for (const field of contextFields) {
		if (!properties || !(field in properties)) {
			throw new Error(
				`openapi.json: ${schema} does not log the call context field ${field}`,
			);
		}
	}
}

const registry = document["x-xboct-operations"];
if (!registry || typeof registry !== "object" || Array.isArray(registry)) {
	throw new Error("openapi.json: x-xboct-operations is missing");
}
const routePolicy = {};
for (const [path, item] of Object.entries(document.paths)) {
	const methods = Object.entries(item).filter(([method]) =>
		["get", "post", "put", "patch", "delete"].includes(method),
	);
	if (methods.length === 0) {
		throw new Error(`openapi.json: ${path} must describe at least one method`);
	}
	for (const [method, operation] of methods) {
		const kind = operation?.["x-xboct-kind"];
		if (kind !== "query" && kind !== "command") {
			throw new Error(
				`openapi.json: ${method.toUpperCase()} ${path} has no valid x-xboct-kind`,
			);
		}
		const requiresAuth = !(
			Array.isArray(operation.security) && operation.security.length === 0
		);
		routePolicy[`${method.toUpperCase()} ${path}`] = {
			kind,
			requiresAuth,
		};
	}
}
for (const [name, kind] of Object.entries(registry)) {
	if (kind !== "query" && kind !== "command") {
		throw new Error(
			`openapi.json: x-xboct-operations.${name} has no valid kind`,
		);
	}
	const path = `/api/${name}`;
	if (!document.paths[path]?.post) {
		throw new Error(`openapi.json: operation ${name} has no POST path ${path}`);
	}
	if (routePolicy[`POST ${path}`]?.kind !== kind) {
		throw new Error(
			`openapi.json: operation ${name} kind disagrees with its route`,
		);
	}
}

const names = {
	Status: "STATUSES",
	Priority: "PRIORITIES",
	Estimate: "ESTIMATES",
	ClosedReason: "CLOSED_REASONS",
};
const lines = Object.entries(names).map(([schema, constant]) => {
	const values = schemas[schema]?.enum;
	if (!Array.isArray(values)) {
		throw new Error(
			`openapi.json: components.schemas.${schema}.enum is missing`,
		);
	}
	return `export const ${constant} = [${values.map((value) => JSON.stringify(value)).join(", ")}] as const;`;
});

function list(name) {
	const values = constants[name];
	if (!Array.isArray(values)) {
		throw new Error(`openapi.json: x-xboct-constants.${name} is missing`);
	}
	return `[${values.map((value) => JSON.stringify(value)).join(", ")}] as const`;
}

function record(name) {
	const entries = constants[name];
	if (!entries || typeof entries !== "object" || Array.isArray(entries)) {
		throw new Error(`openapi.json: x-xboct-constants.${name} is missing`);
	}
	const fields = Object.entries(entries).map(
		([key, value]) => `${JSON.stringify(key)}: ${JSON.stringify(value)}`,
	);
	return `{${fields.join(", ")}} as const`;
}

function scalar(name) {
	const value = constants[name];
	if (typeof value !== "string" && typeof value !== "number") {
		throw new Error(`openapi.json: x-xboct-constants.${name} is missing`);
	}
	return JSON.stringify(value);
}

const sameOrder = (left, right) =>
	Array.isArray(right) &&
	left.length === right.length &&
	left.every((value, index) => value === right[index]);
const statuses = schemas.Status.enum;
const priorities = schemas.Priority.enum;
if (!sameOrder(statuses, constants.statuses)) {
	throw new Error("openapi.json: status constants disagree with Status.enum");
}
if (!sameOrder(priorities, constants.priorities)) {
	throw new Error(
		"openapi.json: priority constants disagree with Priority.enum",
	);
}
const grouped = [
	...constants.defaultStatuses,
	...constants.closedStatuses,
].sort();
const all = [...statuses].sort();
if (
	grouped.length !== all.length ||
	grouped.some((value, index) => value !== all[index])
) {
	throw new Error(
		"openapi.json: default and closed statuses must cover all statuses once",
	);
}
const childrenCounts = schemas.ChildrenCounts?.properties;
if (
	!childrenCounts ||
	Object.keys(childrenCounts).length !== statuses.length + 1 ||
	statuses.some((status) => !(status in childrenCounts)) ||
	!("total" in childrenCounts)
) {
	throw new Error(
		"openapi.json: ChildrenCounts must carry every status and total",
	);
}
if (
	Object.values(constants.statusByReason).some(
		(value) => !constants.closedStatuses.includes(value),
	)
) {
	throw new Error(
		"openapi.json: a close reason maps to a status that is not closed",
	);
}

const routePolicyEntries = Object.entries(routePolicy)
	.map(
		([path, policy]) =>
			`${JSON.stringify(path)}: { kind: ${JSON.stringify(policy.kind)}, requiresAuth: ${policy.requiresAuth} }`,
	)
	.join(", ");

lines.push(
	`export type RouteKind = "query" | "command";`,
	`export interface RoutePolicy { readonly kind: RouteKind; readonly requiresAuth: boolean; }`,
	`export const ROUTE_POLICY = {${routePolicyEntries}} as const satisfies Readonly<Record<string, RoutePolicy>>;`,
	`export const ACTIVE_STATUSES = ${list("activeStatuses")};`,
	`export const CLOSED_STATUSES = ${list("closedStatuses")};`,
	`export const DEFAULT_STATUSES = ${list("defaultStatuses")};`,
	`export const STATUS_RANK = ${record("statusRanks")};`,
	`export const PRIORITY_RANK = ${record("priorityRanks")};`,
	`export const STATUS_BY_REASON = ${record("statusByReason")};`,
	`export const CONFLICT_REASON = ${record("conflictReasons")};`,
	`export const INBOX_PROJECT_ID = ${scalar("inboxProjectId")};`,
	`export const INBOX_PROJECT_PREFIX = ${scalar("inboxProjectPrefix")};`,
	`export const RESERVED_PROJECT_PREFIXES = ${list("reservedProjectPrefixes")};`,
	`export const BLOCKED_REASON_MAX_LENGTH = ${scalar("blockedReasonMaxLength")};`,
	`export const CLIENT_HEADER = ${scalar("clientHeader")};`,
	`export const CALL_CONTEXT_FIELDS = ${list("contextFields")};`,
	`export type CallContextField = (typeof CALL_CONTEXT_FIELDS)[number];`,
);
writeFileSync(enums, `${lines.join("\n")}\n`);

console.log("wrote src/lib/api/schema.d.ts and src/lib/api/enums.ts");
