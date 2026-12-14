export interface AuthState {
	mode: "local" | "required";
	authenticated: boolean;
	username: string | null;
}

export async function fetchAuthState(
	fetchImpl: typeof fetch = fetch,
): Promise<AuthState> {
	const response = await fetchImpl("/api/auth/state", {
		credentials: "same-origin",
	});
	if (!response.ok) {
		throw new Error(
			`cannot read the authentication state (${response.status})`,
		);
	}
	return (await response.json()) as AuthState;
}

export async function login(username: string, password: string): Promise<void> {
	const response = await fetch("/api/auth/login", {
		method: "POST",
		credentials: "same-origin",
		headers: { "content-type": "application/json" },
		body: JSON.stringify({ username, password }),
	});
	if (!response.ok) {
		const body = (await response.json().catch(() => null)) as {
			message?: string;
		} | null;
		throw new Error(body?.message ?? `sign in failed (${response.status})`);
	}
}

export async function logout(): Promise<void> {
	const response = await fetch("/api/auth/logout", {
		method: "POST",
		credentials: "same-origin",
	});
	if (!response.ok) {
		throw new Error(`sign out failed (${response.status})`);
	}
}
