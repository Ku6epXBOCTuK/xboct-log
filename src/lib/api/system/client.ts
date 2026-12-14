import createClient from "openapi-fetch";
import { CONFLICT_REASON, OP_KIND } from "#lib/api/enums.ts";
import type { components, paths } from "#lib/api/schema.d.ts";
import { CLIENT_ID } from "#lib/client/id.ts";
import { createTimedFetch } from "#lib/client/timed-fetch.ts";
import { CLIENT_HEADER } from "#lib/types.ts";
import { goto } from "$app/navigation";
import { resolve } from "$app/paths";

export type { TimedFetchOptions } from "#lib/client/timed-fetch.ts";
export { createTimedFetch } from "#lib/client/timed-fetch.ts";

export class ApiError extends Error {
	readonly status: number;
	readonly kind: string;
	readonly reason?: components["schemas"]["Error"]["reason"];

	constructor(
		status: number,
		kind: string,
		message: string,
		reason?: components["schemas"]["Error"]["reason"],
	) {
		super(message);
		this.name = "ApiError";
		this.status = status;
		this.kind = kind;
		this.reason = reason;
	}
}

export function isStaleWrite(error: unknown): boolean {
	return (
		error instanceof ApiError && error.reason === CONFLICT_REASON.StaleVersion
	);
}

const kinds: Readonly<Record<string, string | undefined>> = OP_KIND;

export function canRetry(request: Request): boolean {
	const op = new URL(request.url).pathname.split("/")[2] ?? "";
	return kinds[op] === "query";
}

export const client = createClient<paths>({
	fetch: createTimedFetch({ retryWhen: canRetry }),
	headers: { [CLIENT_HEADER]: CLIENT_ID },
});

type PathName<P> = P extends `/api/${infer Name}` ? Name : never;
type ApiOp = PathName<keyof paths>;

export function apiPath<K extends ApiOp>(op: K): `/api/${K}` {
	return `/api/${op}`;
}

type Answer<T> =
	| { data: T; error?: never; response: Response }
	| { data?: never; error: components["schemas"]["Error"]; response: Response };

export function unwrap<T>(answer: Answer<T>): T {
	const { data, error, response } = answer;
	if (error !== undefined) {
		if (
			response.status === 401 &&
			typeof window !== "undefined" &&
			window.location.pathname !== "/login"
		) {
			void goto(resolve("/login"));
		}
		throw new ApiError(
			response.status,
			error.kind,
			error.message,
			error.reason,
		);
	}
	if (data === undefined) {
		throw new ApiError(response.status, "empty", "the server returned no body");
	}
	return data;
}
