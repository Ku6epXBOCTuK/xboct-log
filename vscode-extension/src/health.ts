export const APP_NAME = "xboct-log";

const HEALTH_TIMEOUT_MS = 1500;

export type HealthResult =
	| { kind: "ready" }
	| { kind: "unreachable" }
	| { kind: "unexpected" };

export async function checkHealth(serverUrl: string): Promise<HealthResult> {
	let response: Response;
	try {
		response = await fetch(`${serverUrl}/api/health`, {
			signal: AbortSignal.timeout(HEALTH_TIMEOUT_MS),
		});
	} catch {
		return { kind: "unreachable" };
	}

	if (!response.ok) return { kind: "unexpected" };

	let body: unknown;
	try {
		body = await response.json();
	} catch {
		return { kind: "unexpected" };
	}

	return isHealth(body) ? { kind: "ready" } : { kind: "unexpected" };
}

function isHealth(value: unknown): boolean {
	if (typeof value !== "object" || value === null) return false;
	const body = value as Record<string, unknown>;
	return (
		body.ok === true &&
		body.app === APP_NAME &&
		typeof body.version === "string" &&
		body.version.trim() !== "" &&
		typeof body.instanceId === "string" &&
		body.instanceId.trim() !== ""
	);
}
