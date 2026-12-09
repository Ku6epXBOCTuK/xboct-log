import createClient from "openapi-fetch";
import { CONFLICT_REASON, OP_KIND } from "#lib/api/enums.ts";
import type { components, paths } from "#lib/api/schema.d.ts";
import { CLIENT_ID } from "#lib/client/id.ts";
import {
	reportReachable,
	reportUnreachable,
} from "#lib/client/reachability.ts";
import { CLIENT_HEADER } from "#lib/types.ts";

const TIMEOUT_MS = 8_000;
const RETRY_DELAYS_MS = [300, 900] as const;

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

function delay(ms: number): Promise<void> {
	return new Promise((resolve) => setTimeout(resolve, ms));
}

function retryable(error: unknown): boolean {
	return (
		error instanceof TypeError ||
		(error instanceof DOMException && error.name === "TimeoutError")
	);
}

export interface TimedFetchOptions {
	fetch?: typeof fetch;
	timeoutMs?: number;
	retryDelaysMs?: readonly number[];
	retryWhen?: (request: Request) => boolean;
}

export function createTimedFetch(
	options: TimedFetchOptions = {},
): (input: Request) => Promise<Response> {
	const base = options.fetch ?? globalThis.fetch;
	const timeoutMs = options.timeoutMs ?? TIMEOUT_MS;
	const retryDelaysMs = options.retryDelaysMs ?? RETRY_DELAYS_MS;
	const retryWhen = options.retryWhen ?? (() => false);

	return async (request) => {
		const caller = request.signal;
		for (let attempt = 0; ; attempt++) {
			const signal = AbortSignal.any([caller, AbortSignal.timeout(timeoutMs)]);
			try {
				const response = await base(request.clone(), { signal });
				reportReachable();
				return response;
			} catch (error) {
				if (caller.aborted) {
					throw error;
				}
				if (
					attempt >= retryDelaysMs.length ||
					!retryable(error) ||
					!retryWhen(request)
				) {
					reportUnreachable();
					throw error;
				}
				await delay(retryDelaysMs[attempt]);
			}
		}
	};
}

const kinds: Readonly<Record<string, string | undefined>> = OP_KIND;

export function canRetry(request: Request): boolean {
	const op = new URL(request.url).pathname.slice("/api/".length);
	return kinds[op] === "query";
}

export const client = createClient<paths>({
	fetch: createTimedFetch({ retryWhen: canRetry }),
	headers: { [CLIENT_HEADER]: CLIENT_ID },
});

type PathName<P> = P extends `/api/${infer Name}` ? Name : never;
type ApiOp = PathName<keyof paths> & components["schemas"]["OpName"];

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
