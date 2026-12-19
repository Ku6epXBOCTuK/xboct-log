import {
	type AccountCreateInput,
	type AccountDetails,
	type AccountSummary,
	createAccount as createAccountRequest,
	fetchAccount,
	fetchAccounts,
	resetAccountPassword,
	revokeAccountSessions,
	revokeAccountTokensAndOAuth,
} from "#lib/api/auth/accounts.ts";
import { messageOf } from "#lib/tasks/presentation/display.ts";

interface Options {
	currentUsername: () => string | null;
	onSignedOut: () => Promise<void>;
}

export function createUsersPage(options: Options) {
	let accounts = $state<AccountSummary[]>([]);
	let selected = $state<string | null>(null);
	let details = $state<AccountDetails | null>(null);
	let loaded = $state(false);
	let loadingDetails = $state(false);
	let busy = $state<string | null>(null);
	let error = $state<string | null>(null);
	let notice = $state<string | null>(null);

	function isCurrentUser(username: string): boolean {
		const current = options.currentUsername();
		return current !== null && current.toLowerCase() === username.toLowerCase();
	}

	async function reloadList(): Promise<void> {
		const result = await fetchAccounts();
		accounts = result.accounts;
		if (
			selected !== null &&
			!accounts.some((account) => account.username === selected)
		) {
			selected = null;
			details = null;
		}
	}

	async function refreshDetails(username: string): Promise<void> {
		const result = await fetchAccount(username);
		if (selected === username) details = result;
	}

	async function run(key: string, work: () => Promise<void>): Promise<boolean> {
		if (busy !== null) return false;
		error = null;
		notice = null;
		busy = key;
		try {
			await work();
			return true;
		} catch (cause) {
			error = messageOf(cause);
			return false;
		} finally {
			busy = null;
		}
	}

	async function load(): Promise<void> {
		error = null;
		try {
			await reloadList();
			if (selected !== null) await refreshDetails(selected);
		} catch (cause) {
			error = messageOf(cause);
		} finally {
			loaded = true;
		}
	}

	async function select(username: string): Promise<void> {
		selected = username;
		notice = null;
		error = null;
		loadingDetails = true;
		try {
			await refreshDetails(username);
		} catch (cause) {
			error = messageOf(cause);
			if (selected === username) details = null;
		} finally {
			loadingDetails = false;
		}
	}

	async function create(input: AccountCreateInput): Promise<boolean> {
		return run("create", async () => {
			const created = await createAccountRequest(input);
			await reloadList();
			selected = created.username;
			await refreshDetails(created.username);
			notice = `User ${created.username} created.`;
		});
	}

	async function resetPassword(
		username: string,
		password: string,
	): Promise<boolean> {
		return run("reset", async () => {
			await resetAccountPassword(username, password);
			if (isCurrentUser(username)) {
				await options.onSignedOut();
				return;
			}
			await refreshDetails(username);
			notice = `Password for ${username} reset. Sessions, tokens and apps were revoked.`;
		});
	}

	async function revokeSessions(username: string): Promise<boolean> {
		return run("sessions", async () => {
			await revokeAccountSessions(username);
			if (isCurrentUser(username)) {
				await options.onSignedOut();
				return;
			}
			await refreshDetails(username);
			notice = `Sessions of ${username} revoked.`;
		});
	}

	async function revokeTokens(username: string): Promise<boolean> {
		return run("tokens", async () => {
			await revokeAccountTokensAndOAuth(username);
			await refreshDetails(username);
			notice = `Tokens and connected apps of ${username} revoked.`;
		});
	}

	return {
		get accounts() {
			return accounts;
		},
		get selected() {
			return selected;
		},
		get details() {
			return details;
		},
		get loaded() {
			return loaded;
		},
		get loadingDetails() {
			return loadingDetails;
		},
		get busy() {
			return busy;
		},
		get error() {
			return error;
		},
		get notice() {
			return notice;
		},
		isBusy(key: string) {
			return busy === key;
		},
		load,
		select,
		create,
		resetPassword,
		revokeSessions,
		revokeTokens,
	};
}

export type UsersPage = ReturnType<typeof createUsersPage>;
