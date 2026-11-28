import { apiPath, client, unwrap } from "#lib/api/system/client.ts";
import type {
	BackupItem,
	BackupKind,
	RestoreOutcome,
	SnapshotInfo,
} from "#lib/types.ts";

export async function createBackup(
	input: Record<string, never> = {},
): Promise<{ path: string }> {
	return unwrap(await client.POST(apiPath("backup_create"), { body: input }));
}

export async function listBackupFiles(
	input: Record<string, never> = {},
): Promise<{ items: BackupItem[] }> {
	return unwrap(await client.POST(apiPath("backup_list"), { body: input }));
}

export async function inspectBackup(input: {
	kind: BackupKind;
	name: string;
}): Promise<SnapshotInfo> {
	return unwrap(await client.POST(apiPath("backups_inspect"), { body: input }));
}

export async function applyBackup(input: {
	kind: BackupKind;
	name: string;
}): Promise<RestoreOutcome> {
	return unwrap(await client.POST(apiPath("backups_restore"), { body: input }));
}
