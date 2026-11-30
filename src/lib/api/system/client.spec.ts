import { afterEach, describe, expect, it, vi } from "vitest";
import { createTimedFetch } from "#lib/api/system/client.ts";
import { watchReachability } from "#lib/client/reachability.ts";

const URL = "http://localhost/api/tasks_list";
const options = { timeoutMs: 20, retryDelaysMs: [1] };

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
});
