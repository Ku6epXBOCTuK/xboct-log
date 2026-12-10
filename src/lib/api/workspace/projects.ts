import type { Body, Reply } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";

export type ProjectWithCounts = Reply<"projects_list">["items"][number];
export type ProjectRef = Reply<"projects_get">;
export type ScopeWithCounts = Reply<"scopes_list">["items"][number];

export async function getProjects(input: Body<"projects_list"> = {}) {
	return unwrap(await client.POST(apiPath("projects_list"), { body: input }))
		.items;
}

export async function getProject(input: Body<"projects_get">) {
	return unwrap(await client.POST(apiPath("projects_get"), { body: input }));
}

export async function createProject(input: Body<"projects_create">) {
	return unwrap(await client.POST(apiPath("projects_create"), { body: input }));
}

export async function updateProject(input: Body<"projects_update">) {
	return unwrap(await client.POST(apiPath("projects_update"), { body: input }));
}

export async function getScopes(input: Body<"scopes_list"> = {}) {
	return unwrap(await client.POST(apiPath("scopes_list"), { body: input }))
		.items;
}

export async function getScope(input: Body<"scopes_get">) {
	return unwrap(await client.POST(apiPath("scopes_get"), { body: input }));
}

export async function getScopedProjectIds(
	input: Body<"scopes_project_ids"> = {},
) {
	return unwrap(
		await client.POST(apiPath("scopes_project_ids"), { body: input }),
	).items;
}

export async function createScope(input: Body<"scopes_create">) {
	return unwrap(await client.POST(apiPath("scopes_create"), { body: input }));
}

export async function updateScope(input: Body<"scopes_update">) {
	return unwrap(await client.POST(apiPath("scopes_update"), { body: input }));
}

export async function deleteScope(input: Body<"scopes_delete">) {
	return unwrap(await client.POST(apiPath("scopes_delete"), { body: input }));
}
