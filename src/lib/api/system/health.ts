import type { Reply } from "#lib/api/contract.ts";
import { apiPath } from "#lib/api/system/client.ts";

const TIMEOUT_MS = 2_000;
const APP_NAME = "xboct-log";

export type Health = Reply<"health">;

export async function getHealth(
	fetchImpl: typeof fetch = globalThis.fetch,
): Promise<Health> {
	const response = await fetchImpl(apiPath("health"), {
		cache: "no-store",
		headers: { accept: "application/json" },
		signal: AbortSignal.timeout(TIMEOUT_MS),
	});
	if (!response.ok) {
		throw new Error(`the backend answered ${response.status}`);
	}
	const health = (await response.json()) as Partial<Health>;
	if (
		health.ok !== true ||
		health.app !== APP_NAME ||
		typeof health.instanceId !== "string"
	) {
		throw new Error("the answer is not a health report of xboct-log");
	}
	return health as Health;
}
