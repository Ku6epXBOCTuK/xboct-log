import {
	reportReachable,
	reportUnreachable,
} from "#lib/client/reachability.ts";

const TIMEOUT_MS = 8_000;
const RETRY_DELAYS_MS = [300, 900] as const;

export interface TimedFetchOptions {
	fetch?: typeof fetch;
	timeoutMs?: number;
	retryDelaysMs?: readonly number[];
	retryWhen?: (request: Request) => boolean;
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
