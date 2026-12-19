import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { checkHealth } from "./health";

const URL = "https://tracker.example";
const HEALTH = {
	ok: true,
	app: "xboct-log",
	version: "0.26.0",
	instanceId: "019b5f6a7c8d7e128abc9def01234567",
};

function jsonResponse(body: unknown, status = 200): Response {
	return new Response(JSON.stringify(body), {
		status,
		headers: { "content-type": "application/json" },
	});
}

const fetchMock = vi.fn<typeof fetch>();

beforeEach(() => {
	vi.stubGlobal("fetch", fetchMock);
});

afterEach(() => {
	vi.unstubAllGlobals();
	fetchMock.mockReset();
});

it("accepts a valid health report from the configured address", async () => {
	fetchMock.mockResolvedValueOnce(jsonResponse(HEALTH));

	await expect(checkHealth(URL)).resolves.toEqual({ kind: "ready" });
	expect(fetchMock.mock.calls[0]?.[0]).toBe(`${URL}/api/health`);
});

it("rejects an answer that is not an xboct-log health report", async () => {
	const invalidBodies = [
		{ ...HEALTH, ok: false },
		{ ...HEALTH, app: "other" },
		{ ...HEALTH, version: "" },
		{ ...HEALTH, instanceId: " " },
		{ ok: true, app: "xboct-log", version: "0.26.0" },
	];

	for (const body of invalidBodies) {
		fetchMock.mockResolvedValueOnce(jsonResponse(body));
		await expect(checkHealth(URL)).resolves.toEqual({ kind: "unexpected" });
	}
});

it("rejects a non-successful or non-json answer", async () => {
	fetchMock.mockResolvedValueOnce(jsonResponse(HEALTH, 503));
	await expect(checkHealth(URL)).resolves.toEqual({ kind: "unexpected" });

	fetchMock.mockResolvedValueOnce(new Response("not json", { status: 200 }));
	await expect(checkHealth(URL)).resolves.toEqual({ kind: "unexpected" });
});

it("reports an unreachable server when the request fails", async () => {
	fetchMock.mockRejectedValueOnce(new TypeError("fetch failed"));

	await expect(checkHealth(URL)).resolves.toEqual({ kind: "unreachable" });
});
