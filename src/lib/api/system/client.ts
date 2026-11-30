import createClient from "openapi-fetch";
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

	constructor(status: number, kind: string, message: string) {
		super(message);
		this.name = "ApiError";
		this.status = status;
		this.kind = kind;
	}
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
}

export function createTimedFetch(
	options: TimedFetchOptions = {},
): (input: Request) => Promise<Response> {
	const base = options.fetch ?? globalThis.fetch;
	const timeoutMs = options.timeoutMs ?? TIMEOUT_MS;
	const retryDelaysMs = options.retryDelaysMs ?? RETRY_DELAYS_MS;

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
				if (attempt >= retryDelaysMs.length || !retryable(error)) {
					reportUnreachable();
					throw error;
				}
				await delay(retryDelaysMs[attempt]);
			}
		}
	};
}

export const client = createClient<paths>({
	fetch: createTimedFetch(),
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
		throw new ApiError(response.status, error.kind, error.message);
	}
	if (data === undefined) {
		throw new ApiError(response.status, "empty", "the server returned no body");
	}
	return data;
}
