export interface SecretStorage {
	get(key: string): PromiseLike<string | undefined>;
	store(key: string, value: string): PromiseLike<void>;
	delete(key: string): PromiseLike<void>;
}

export type SessionState =
	| { readonly kind: "signed-out" }
	| { readonly kind: "signed-in"; readonly token: string };

const SESSION_KEY_PREFIX = "xboctLog.session.";

export function isSessionToken(value: string): boolean {
	return /^[\x21-\x7e]+$/.test(value);
}

export class OriginSession {
	readonly #storage: SecretStorage;
	readonly #key: string;
	#state: SessionState | undefined;
	#writes: Promise<unknown> = Promise.resolve();

	constructor(storage: SecretStorage, origin: string) {
		this.#storage = storage;
		this.#key = `${SESSION_KEY_PREFIX}${origin}`;
	}

	async current(): Promise<SessionState> {
		if (this.#state !== undefined) return this.#state;
		const stored = await this.#storage.get(this.#key);
		if (this.#state === undefined) {
			if (stored === undefined || stored === "") {
				this.#state = { kind: "signed-out" };
			} else if (!isSessionToken(stored)) {
				throw new Error("The stored session token is not valid.");
			} else {
				this.#state = { kind: "signed-in", token: stored };
			}
		}
		return this.#requireState();
	}

	signIn(token: string): Promise<void> {
		if (!isSessionToken(token)) {
			return Promise.reject(
				new Error("The server returned an invalid session token."),
			);
		}
		return this.#enqueueWrite(async () => {
			try {
				await this.#storage.store(this.#key, token);
			} catch (error) {
				this.#state = { kind: "signed-out" };
				throw error;
			}
			this.#state = { kind: "signed-in", token };
		});
	}

	signOut(token?: string): Promise<void> {
		return this.#enqueueWrite(async () => {
			if (token !== undefined) {
				const state = this.#state;
				if (state?.kind !== "signed-in" || state.token !== token) return;
			}
			this.#state = { kind: "signed-out" };
			await this.#storage.delete(this.#key);
		});
	}

	#enqueueWrite<T>(task: () => Promise<T>): Promise<T> {
		const result = this.#writes.then(task, task);
		this.#writes = result.then(
			() => undefined,
			() => undefined,
		);
		return result;
	}

	#requireState(): SessionState {
		const state = this.#state;
		if (state === undefined) {
			throw new Error("The session state is not loaded.");
		}
		return state;
	}
}
