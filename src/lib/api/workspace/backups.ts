import type { Body } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export async function createBackup(input: Body<"backup_create"> = {}) {
	return unwrap(await client.POST(apiPath("backup_create"), { body: input }));
}

export async function listBackupFiles(input: Body<"backup_list"> = {}) {
	return unwrap(await client.POST(apiPath("backup_list"), { body: input }));
}

export async function inspectBackup(input: Body<"backups_inspect">) {
	return unwrap(await client.POST(apiPath("backups_inspect"), { body: input }));
}

export async function applyBackup(input: Body<"backups_restore">) {
	return unwrap(await client.POST(apiPath("backups_restore"), { body: input }));
}
