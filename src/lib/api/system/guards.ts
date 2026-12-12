import type { components } from "#lib/api/schema.d.ts";
import type { ActivityChange, Task } from "#lib/types.ts";
import { ApiError } from "./client.ts";

type Document = components["schemas"]["Document"];
type FieldDelta = components["schemas"]["FieldDelta"];

function contractError(op: string, entity: string): ApiError {
	return new ApiError(200, "contract", `${op} returned a projected ${entity}`);
}

export function requireTask(value: unknown, op: string): Task {
	if (
		typeof value !== "object" ||
		value === null ||
		!Array.isArray((value as Task).plan_ids) ||
		!Array.isArray((value as Task).blocked_by)
	) {
		throw contractError(op, "task");
	}
	return value as Task;
}

export function requireDocument(value: unknown, op: string): Document {
	if (
		typeof value !== "object" ||
		value === null ||
		typeof (value as Document).kind !== "string" ||
		typeof (value as Document).body !== "string"
	) {
		throw contractError(op, "document");
	}
	return value as Document;
}

export function requireTasks(values: unknown[], op: string): Task[] {
	return values.map((value) => requireTask(value, op));
}

export function requireDocuments(values: unknown[], op: string): Document[] {
	return values.map((value) => requireDocument(value, op));
}

export function requireChanges(value: unknown, op: string): ActivityChange[] {
	if (!Array.isArray(value)) {
		throw contractError(op, "changes");
	}
	return value.map((item) => {
		if (
			typeof item !== "object" ||
			item === null ||
			typeof (item as FieldDelta).field !== "string" ||
			!("from" in item) ||
			!("to" in item)
		) {
			throw contractError(op, "change");
		}
		return item as ActivityChange;
	});
}
