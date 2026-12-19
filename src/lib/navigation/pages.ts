import type { AuthState } from "#lib/api/auth/session.ts";
import type { NavId } from "./ids.ts";

export type PageAccess = "signedIn" | "trackerAdmin" | "accountsAdmin";

export interface PageConfig {
	path: `/${string}`;
	access: PageAccess;
	standalone: boolean;
}

export const PAGES = {
	tasks: { path: "/tasks", access: "signedIn", standalone: false },
	kanban: { path: "/kanban", access: "signedIn", standalone: false },
	activity: { path: "/activity", access: "trackerAdmin", standalone: false },
	deleted: { path: "/deleted", access: "signedIn", standalone: false },
	plans: { path: "/plans", access: "signedIn", standalone: false },
	documents: { path: "/documents", access: "signedIn", standalone: false },
	tags: { path: "/tags", access: "signedIn", standalone: true },
	backups: { path: "/backups", access: "trackerAdmin", standalone: true },
	users: { path: "/users", access: "accountsAdmin", standalone: true },
	account: { path: "/account", access: "signedIn", standalone: true },
} as const satisfies Record<NavId, PageConfig>;

export function pageFor(id: NavId): PageConfig {
	return PAGES[id];
}

export function pageForPath(pathname: string): PageConfig | null {
	for (const id of Object.keys(PAGES) as NavId[]) {
		const page = PAGES[id];
		if (pathname === page.path || pathname.startsWith(`${page.path}/`)) {
			return page;
		}
	}
	return null;
}

export function isPagePath(pathname: string): boolean {
	return (Object.keys(PAGES) as NavId[]).some(
		(id) => PAGES[id].path === pathname,
	);
}

export function isStandalonePath(pathname: string): boolean {
	return pageForPath(pathname)?.standalone === true;
}

export function allows(auth: AuthState, access: PageAccess): boolean {
	if (auth.mode === "local") return access !== "accountsAdmin";
	if (auth.session === null) return false;
	return access === "signedIn" || auth.session.role === "admin";
}
