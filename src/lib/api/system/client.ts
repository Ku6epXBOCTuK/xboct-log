import createClient from "openapi-fetch";
import {
	CONFLICT_REASON,
	ROUTE_POLICY,
	type RoutePolicy,
} from "#lib/api/enums.ts";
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

function matchesRouteTemplate(template: string, pathname: string): boolean {
	const routeParts = template.split("/");
	const pathParts = pathname.split("/");
	return (
		routeParts.length === pathParts.length &&
		routeParts.every((part, index) => {
			const actual = pathParts[index];
			if (part.startsWith("{") && part.endsWith("}")) {
				return actual.length > 0;
			}
			return part === actual;
		})
	);
}

function routePolicy(request: Request): RoutePolicy | undefined {
	const pathname = new URL(request.url).pathname;
	const method = request.method.toUpperCase();
	const policies = ROUTE_POLICY as Readonly<
		Record<string, RoutePolicy | undefined>
	>;
	const exact = policies[`${method} ${pathname}`];
	if (exact) return exact;
	for (const [key, policy] of Object.entries(policies)) {
		if (!policy) continue;
		const separator = key.indexOf(" ");
		if (key.slice(0, separator) !== method) continue;
		if (matchesRouteTemplate(key.slice(separator + 1), pathname)) return policy;
	}
	return undefined;
}

export function canRetry(request: Request): boolean {
	return routePolicy(request)?.kind === "query";
}

function requiresAuth(request: Request): boolean {
	return routePolicy(request)?.requiresAuth === true;
}

function redirectToLogin(): void {
	if (typeof window !== "undefined") void goto(resolve("/login"));
}

export function createApiFetch(
	fetchImpl: (request: Request) => Promise<Response> = createTimedFetch({
		retryWhen: canRetry,
	}),
	redirect: () => void = redirectToLogin,
): (request: Request) => Promise<Response> {
	return async (request) => {
		const response = await fetchImpl(request);
		if (response.status === 401 && requiresAuth(request)) redirect();
		return response;
	};
}

export const client = createClient<paths>({
	fetch: createApiFetch(),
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
