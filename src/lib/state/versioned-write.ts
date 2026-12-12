import { isStaleWrite } from "#lib/api/system/client.ts";

export type WriteResult<T> =
	| { kind: "ok"; value: T }
	| { kind: "stale"; value: T }
	| { kind: "failed" };

export type WriteFailure = "failed" | "stale";

export async function versionedWrite<T>(
	write: () => Promise<T>,
	reread: () => Promise<T>,
): Promise<WriteResult<T>> {
	try {
		return { kind: "ok", value: await write() };
	} catch (error) {
		if (!isStaleWrite(error)) return { kind: "failed" };
		try {
			return { kind: "stale", value: await reread() };
		} catch {
			return { kind: "failed" };
		}
	}
}
