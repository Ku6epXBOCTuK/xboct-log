import type { Reply } from "#lib/api/contract.ts";
import { apiPath, client, unwrap } from "#lib/api/system/client.ts";
import type { ScopeDeleteReport } from "#lib/api/types.ts";
import type { Project, Scope } from "#lib/types.ts";

export type ProjectWithCounts = Reply<"projects_list">["items"][number];

export async function getProjects(
	input: { includeArchived?: boolean; q?: string; repo?: string } = {},
): Promise<ProjectWithCounts[]> {
	const answer = await client.POST(apiPath("projects_list"), { body: input });
	return unwrap(answer).items;
}

export type ProjectRef = Reply<"projects_get">;

export async function getProject(input: {
	project_id: string;
}): Promise<ProjectRef> {
	return unwrap(await client.POST(apiPath("projects_get"), { body: input }));
}

export async function createProject(input: {
	project_id?: string;
	name: string;
	prefix: string;
	repo?: string | null;
}): Promise<Project> {
	return unwrap(await client.POST(apiPath("projects_create"), { body: input }));
}

export async function updateProject(input: {
	project_id: string;
	patch: { name?: string; archived?: boolean; repo?: string | null };
}): Promise<Project> {
	return unwrap(await client.POST(apiPath("projects_update"), { body: input }));
}

export type ScopeWithCounts = Reply<"scopes_list">["items"][number];

export async function getScopes(
	input: { project_id?: string } = {},
): Promise<ScopeWithCounts[]> {
	const answer = await client.POST(apiPath("scopes_list"), { body: input });
	return unwrap(answer).items;
}

export async function getScope(input: {
	scope_id: number;
}): Promise<ScopeWithCounts> {
	return unwrap(await client.POST(apiPath("scopes_get"), { body: input }));
}

export async function getScopedProjectIds(
	input: Record<string, never> = {},
): Promise<string[]> {
	const answer = await client.POST(apiPath("scopes_project_ids"), {
		body: input,
	});
	return unwrap(answer).items;
}

export async function createScope(input: {
	project_id: string;
	name: string;
}): Promise<Scope> {
	return unwrap(await client.POST(apiPath("scopes_create"), { body: input }));
}

export async function updateScope(input: {
	scope_id: number;
	patch: { name: string };
}): Promise<Scope> {
	return unwrap(await client.POST(apiPath("scopes_update"), { body: input }));
}

export async function deleteScope(input: {
	scope_id: number;
	dry_run?: boolean;
}): Promise<ScopeDeleteReport> {
	return unwrap(await client.POST(apiPath("scopes_delete"), { body: input }));
}
