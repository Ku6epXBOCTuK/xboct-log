import { goto } from "$app/navigation";
import { resolve } from "$app/paths";
import type { ResolvedPathname } from "$app/types";

export interface StableUri {
	kind: "task" | "document";
	projectId: string;
	number: number;
}

type StableRoute =
	| { kind: "task"; route: "/tasks/[id]"; params: { id: string } }
	| {
			kind: "document";
			route: "/documents/project/[project]/[id]";
			params: { project: string; id: string };
	  };

const URI = /^xboctlog:\/\/(task|document)\/([A-Za-z0-9]+)\/(\d+)$/i;

export function parseStableUri(href: string): StableUri | null {
	const match = URI.exec(href.trim());
	if (match === null) return null;

	const [, rawKind, projectId, rawNumber] = match;
	const number = Number(rawNumber);
	if (!Number.isSafeInteger(number) || number <= 0) return null;

	return {
		kind: rawKind.toLowerCase() === "document" ? "document" : "task",
		projectId,
		number,
	};
}

function stableRoute(href: string): StableRoute | null {
	const reference = parseStableUri(href);
	if (reference === null) return null;

	if (reference.kind === "task") {
		return {
			kind: "task",
			route: "/tasks/[id]",
			params: { id: `${reference.projectId}-${reference.number}` },
		};
	}

	return {
		kind: "document",
		route: "/documents/project/[project]/[id]",
		params: {
			project: reference.projectId,
			id: `${reference.projectId}-DOC-${reference.number}`,
		},
	};
}

export function stableHref(href: string): ResolvedPathname | null {
	const target = stableRoute(href);
	if (target === null) return null;

	if (target.kind === "task") {
		return resolve(target.route, target.params);
	}

	return resolve(target.route, target.params);
}

export function gotoStable(href: string): Promise<void> | null {
	const target = stableRoute(href);
	if (target === null) return null;

	if (target.kind === "task") {
		return goto(resolve(target.route, target.params));
	}

	return goto(resolve(target.route, target.params));
}
