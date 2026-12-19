import { afterEach, describe, expect, it, vi } from "vitest";
import { CONFLICT_REASON } from "#lib/api/enums.ts";
import {
	ApiError,
	apiPath,
	canRetry,
	createApiFetch,
	createTimedFetch,
	isStaleWrite,
	unwrap,
} from "#lib/api/system/client.ts";
import { watchReachability } from "#lib/client/reachability.ts";

const URL = "http://localhost/api/health";
const options = { timeoutMs: 20, retryDelaysMs: [1], retryWhen: () => true };

function hanging(signal?: AbortSignal | null): Promise<Response> {
	if (signal?.aborted) {
		return Promise.reject(signal.reason);
	}
	return new Promise((_, reject) => {
		signal?.addEventListener("abort", () => reject(signal.reason), {
			once: true,
		});
	});
}

let seen: boolean[] = [];
let unwatch: (() => void) | undefined;

function watch(): boolean[] {
	seen = [];
	unwatch = watchReachability((reachable) => seen.push(reachable));
	return seen;
}

afterEach(() => {
	unwatch?.();
	unwatch = undefined;
	seen = [];
	vi.restoreAllMocks();
});

describe("createTimedFetch", () => {
	it("retries a timeout with a fresh signal", async () => {
		const base = vi
			.fn<typeof fetch>()
			.mockImplementationOnce((_input, init) => hanging(init?.signal))
			.mockResolvedValueOnce(new Response(null, { status: 200 }));
		const fetchImpl = createTimedFetch({ ...options, fetch: base });

		const response = await fetchImpl(new Request(URL));

		expect(response.status).toBe(200);
		expect(base).toHaveBeenCalledTimes(2);
	});

	it("gives up after the last retry and reports unreachable", async () => {
		const base = vi
			.fn<typeof fetch>()
			.mockImplementation((_input, init) => hanging(init?.signal));
		const fetchImpl = createTimedFetch({ ...options, fetch: base });
		const events = watch();

		await expect(fetchImpl(new Request(URL))).rejects.toMatchObject({
			name: "TimeoutError",
		});
		expect(base).toHaveBeenCalledTimes(2);
		expect(events).toEqual([false]);
	});

	it("does not retry or report unreachable when the caller aborts", async () => {
		const controller = new AbortController();
		const base = vi.fn<typeof fetch>().mockImplementation((_input, init) => {
			queueMicrotask(() => controller.abort());
			return hanging(init?.signal);
		});
		const fetchImpl = createTimedFetch({ ...options, fetch: base });
		const events = watch();

		await expect(
			fetchImpl(new Request(URL, { signal: controller.signal })),
		).rejects.toMatchObject({ name: "AbortError" });
		expect(base).toHaveBeenCalledTimes(1);
		expect(events).toEqual([]);
	});

	it("does not retry a response that is not a transport error", async () => {
		const base = vi
			.fn<typeof fetch>()
			.mockResolvedValue(new Response(null, { status: 404 }));
		const fetchImpl = createTimedFetch({ ...options, fetch: base });
		const events = watch();

		const response = await fetchImpl(new Request(URL));

		expect(response.status).toBe(404);
		expect(base).toHaveBeenCalledTimes(1);
		expect(events).toEqual([true]);
	});

	it("allows retries only for query operations", () => {
		expect(canRetry(new Request(URL))).toBe(true);
		expect(
			canRetry(
				new Request("http://localhost/api/tasks_create", { method: "POST" }),
			),
		).toBe(false);
		expect(
			canRetry(new Request(`http://localhost${apiPath("auth/state")}`)),
		).toBe(true);
		expect(
			canRetry(
				new Request(`http://localhost${apiPath("auth/login")}`, {
					method: "POST",
				}),
			),
		).toBe(false);
		expect(
			canRetry(
				new Request(`http://localhost${apiPath("auth/logout")}`, {
					method: "POST",
				}),
			),
		).toBe(false);
		expect(canRetry(new Request("http://localhost/api/unknown"))).toBe(false);
		expect(
			canRetry(new Request("http://localhost/api/accounts", { method: "GET" })),
		).toBe(true);
		expect(
			canRetry(
				new Request("http://localhost/api/accounts", { method: "POST" }),
			),
		).toBe(false);
		expect(
			canRetry(
				new Request("http://localhost/api/accounts/alice", { method: "GET" }),
			),
		).toBe(true);
	});

	it("does not retry without a policy", async () => {
		const base = vi.fn<typeof fetch>().mockImplementation((_input, init) => {
			return hanging(init?.signal);
		});
		const fetchImpl = createTimedFetch({
			timeoutMs: 20,
			retryDelaysMs: [1],
			fetch: base,
		});

		await expect(fetchImpl(new Request(URL))).rejects.toMatchObject({
			name: "TimeoutError",
		});
		expect(base).toHaveBeenCalledTimes(1);
	});

	it("does not retry a command with the client policy", async () => {
		const base = vi.fn<typeof fetch>().mockImplementation((_input, init) => {
			return hanging(init?.signal);
		});
		const fetchImpl = createTimedFetch({
			...options,
			fetch: base,
			retryWhen: canRetry,
		});
		const events = watch();

		await expect(
			fetchImpl(
				new Request("http://localhost/api/tasks_create", { method: "POST" }),
			),
		).rejects.toMatchObject({ name: "TimeoutError" });
		expect(base).toHaveBeenCalledTimes(1);
		expect(events).toEqual([false]);
	});
});

describe("createApiFetch", () => {
	function unauthorized() {
		return vi.fn(async () => new Response(null, { status: 401 }));
	}

	it("redirects after an unauthorized protected response", async () => {
		const redirect = vi.fn();
		const apiFetch = createApiFetch(unauthorized(), redirect);

		const response = await apiFetch(
			new Request(`http://localhost${apiPath("tasks_list")}`, {
				method: "POST",
			}),
		);

		expect(response.status).toBe(401);
		expect(redirect).toHaveBeenCalledTimes(1);
	});

	it("does not redirect after an unauthorized public response", async () => {
		for (const path of [
			apiPath("auth/state"),
			apiPath("auth/login"),
			apiPath("auth/logout"),
			apiPath("health"),
		]) {
			const redirect = vi.fn();
			const apiFetch = createApiFetch(unauthorized(), redirect);

			const response = await apiFetch(new Request(`http://localhost${path}`));

			expect(response.status).toBe(401);
			expect(redirect).not.toHaveBeenCalled();
		}
	});

	it("does not redirect after an accepted protected response", async () => {
		const redirect = vi.fn();
		const fetchImpl = vi.fn(async () => new Response(null, { status: 200 }));
		const apiFetch = createApiFetch(fetchImpl, redirect);

		await apiFetch(
			new Request(`http://localhost${apiPath("tasks_list")}`, {
				method: "POST",
			}),
		);

		expect(redirect).not.toHaveBeenCalled();
	});
});

describe("unwrap", () => {
	it("keeps the stale reason on a conflict error", () => {
		let thrown: unknown;
		try {
			unwrap({
				error: {
					kind: "conflict",
					message: "plan changed",
					reason: "stale_version",
				},
				response: new Response(null, { status: 409 }),
			});
		} catch (error) {
			thrown = error;
		}

		expect(thrown).toBeInstanceOf(ApiError);
		expect(isStaleWrite(thrown)).toBe(true);
		expect(thrown).toMatchObject({
			status: 409,
			reason: CONFLICT_REASON.StaleVersion,
		});
	});

	it("does not classify a duplicate key conflict as stale", () => {
		let thrown: unknown;
		try {
			unwrap({
				error: { kind: "conflict", message: "PL-1 is taken" },
				response: new Response(null, { status: 409 }),
			});
		} catch (error) {
			thrown = error;
		}

		expect(isStaleWrite(thrown)).toBe(false);
		expect(thrown).toMatchObject({ status: 409, kind: "conflict" });
	});
});
