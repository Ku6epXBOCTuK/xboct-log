import type { Body } from "#lib/api/contract.ts";
import type { components } from "#lib/api/schema.d.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";
import { requireDocuments } from "#lib/api/system/guards.ts";

export type Document = components["schemas"]["Document"];
export type DocumentKind = components["schemas"]["DocumentKind"];
export type DocumentStatus = components["schemas"]["DocumentStatus"];
export type TextRevision = components["schemas"]["TextRevision"];

export async function getDocuments(input: Body<"documents_list"> = {}) {
	const items = unwrap(
		await client.POST(apiPath("documents_list"), {
			body: { ...input, include_body: true, limit: 1000 },
		}),
	).items;
	return requireDocuments(items, "documents_list");
}

export async function getDocument(input: Body<"documents_get">) {
	return unwrap(await client.POST(apiPath("documents_get"), { body: input }));
}

export async function createDocument(input: Body<"documents_create">) {
	return unwrap(
		await client.POST(apiPath("documents_create"), { body: input }),
	);
}

export async function updateDocument(input: Body<"documents_update">) {
	return unwrap(
		await client.POST(apiPath("documents_update"), { body: input }),
	);
}

export async function deleteDocument(input: Body<"documents_delete">) {
	return unwrap(
		await client.POST(apiPath("documents_delete"), { body: input }),
	);
}

export async function restoreDocument(input: Body<"documents_restore">) {
	return unwrap(
		await client.POST(apiPath("documents_restore"), { body: input }),
	);
}

export async function getDocumentRevisions(
	input: Body<"documents_revisions_list">,
) {
	return unwrap(
		await client.POST(apiPath("documents_revisions_list"), { body: input }),
	).items;
}

export async function getPlanDocuments(input: Body<"plans_documents_list">) {
	const items = unwrap(
		await client.POST(apiPath("plans_documents_list"), {
			body: { ...input, include_body: true, limit: 1000 },
		}),
	).items;
	return requireDocuments(items, "plans_documents_list");
}

export async function linkDocumentToPlan(input: Body<"plans_documents_link">) {
	return unwrap(
		await client.POST(apiPath("plans_documents_link"), { body: input }),
	);
}

export async function unlinkDocumentFromPlan(
	input: Body<"plans_documents_unlink">,
) {
	return unwrap(
		await client.POST(apiPath("plans_documents_unlink"), { body: input }),
	);
}
