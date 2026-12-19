import {
	createServer,
	request as httpRequest,
	type IncomingHttpHeaders,
	type IncomingMessage,
	type OutgoingHttpHeaders,
	type Server,
	type ServerResponse,
} from "node:http";
import type { AddressInfo } from "node:net";
import { afterEach, describe, expect, it } from "vitest";
import { type StartedGateway, startGateway } from "./gateway";
import type { SecretStorage } from "./session";

const cleanups: Array<() => Promise<void>> = [];

afterEach(async () => {
	for (const cleanup of cleanups.splice(0).reverse()) {
		await cleanup();
	}
});

function addressOf(server: Server): AddressInfo {
	const address = server.address();
	if (address === null || typeof address === "string") {
		throw new Error("The server has no address.");
	}
	return address;
}

async function startUpstream(
	handler: (
		request: IncomingMessage,
		response: ServerResponse,
	) => void | Promise<void>,
): Promise<{ origin: string; url: string }> {
	const server = createServer((request, response) => {
		void (async () => {
			await handler(request, response);
		})().catch(() => {
			response.destroy();
		});
	});
	await new Promise<void>((resolve, reject) => {
		server.once("error", reject);
		server.listen(0, "127.0.0.1", () => {
			server.off("error", reject);
			resolve();
		});
	});
	cleanups.push(async () => {
		await new Promise<void>((resolve) => {
			server.close(() => resolve());
			server.closeAllConnections();
		});
	});
	const { port } = addressOf(server);
	return {
		origin: `http://127.0.0.1:${port}`,
		url: `http://127.0.0.1:${port}`,
	};
}

async function startProxy(
	serverUrl: string,
	secrets: SecretStorage,
): Promise<StartedGateway> {
	const gateway = await startGateway({ serverUrl, secrets });
	cleanups.push(() => gateway.close());
	return gateway;
}

async function readBody(request: IncomingMessage): Promise<Buffer> {
	const chunks: Buffer[] = [];
	for await (const chunk of request) {
		chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk));
	}
	return Buffer.concat(chunks);
}

class TestSecrets implements SecretStorage {
	readonly values = new Map<string, string>();
	failStore = false;

	async get(key: string): Promise<string | undefined> {
		return this.values.get(key);
	}

	async store(key: string, value: string): Promise<void> {
		if (this.failStore) throw new Error("secret storage is unavailable");
		this.values.set(key, value);
	}

	async delete(key: string): Promise<void> {
		this.values.delete(key);
	}
}

function sessionKey(origin: string): string {
	return `xboctLog.session.${origin}`;
}

interface CallOptions {
	method?: string;
	headers?: OutgoingHttpHeaders;
	body?: string | Buffer;
}

interface CallResult {
	status: number;
	headers: IncomingHttpHeaders;
	body: Buffer;
}

function call(
	origin: string,
	path: string,
	options: CallOptions = {},
): Promise<CallResult> {
	const url = new URL(origin);
	return new Promise((resolve, reject) => {
		const request = httpRequest(
			{
				hostname: url.hostname,
				port: url.port,
				path,
				method: options.method ?? "GET",
				headers: options.headers,
				agent: false,
			},
			(response) => {
				const chunks: Buffer[] = [];
				response.on("data", (chunk: Buffer) => chunks.push(chunk));
				response.on("error", reject);
				response.on("end", () => {
					resolve({
						status: response.statusCode ?? 0,
						headers: response.headers,
						body: Buffer.concat(chunks),
					});
				});
			},
		);
		request.on("error", reject);
		request.end(options.body);
	});
}

describe("board gateway", () => {
	it("injects the stored session token and strips browser credentials", async () => {
		const seen: Array<{
			method: string | undefined;
			url: string | undefined;
			headers: IncomingHttpHeaders;
			body: Buffer;
		}> = [];
		let upstreamOrigin = "";
		const upstream = await startUpstream(async (request, response) => {
			const body = await readBody(request);
			if (request.url?.startsWith("/api/echo")) {
				seen.push({
					method: request.method,
					url: request.url,
					headers: request.headers,
					body,
				});
				response.writeHead(302, {
					"content-type": "application/json",
					location: `${upstreamOrigin}/tasks?x=1`,
					"set-cookie": "xboct_session=leak; Path=/; HttpOnly",
					"x-upstream": "yes",
				});
				response.end("moved");
				return;
			}
			if (request.url === "/api/external") {
				response.writeHead(302, {
					location: "https://example.com/next",
				});
				response.end();
				return;
			}
			response.writeHead(404);
			response.end();
		});
		upstreamOrigin = upstream.origin;
		const secrets = new TestSecrets();
		secrets.values.set(sessionKey(upstream.origin), "stored-token");
		const gateway = await startProxy(upstream.url, secrets);

		const result = await call(gateway.origin, "/api/echo?x=1", {
			method: "POST",
			headers: {
				authorization: "Bearer leaked",
				"accept-encoding": "gzip",
				"content-type": "text/plain",
				cookie: "xboct_session=leaked",
				origin: gateway.origin,
				referer: "http://evil.example/",
				"x-forwarded-proto": "https",
				"x-xboct-client": "vscode",
				"x-xboct-token": "client-token",
			},
			body: "hello",
		});

		expect(result.status).toBe(302);
		expect(result.headers.location).toBe(`${gateway.origin}/tasks?x=1`);
		expect(result.headers["set-cookie"]).toBeUndefined();
		expect(result.headers["x-upstream"]).toBe("yes");
		expect(result.body.toString("utf8")).toBe("moved");

		const forwarded = seen[0];
		expect(forwarded).toBeDefined();
		if (forwarded === undefined) return;
		expect(forwarded.method).toBe("POST");
		expect(forwarded.url).toBe("/api/echo?x=1");
		expect(forwarded.body.toString("utf8")).toBe("hello");
		expect(forwarded.headers["x-xboct-token"]).toBe("stored-token");
		expect(forwarded.headers["x-xboct-client"]).toBe("vscode");
		expect(forwarded.headers["content-type"]).toBe("text/plain");
		expect(forwarded.headers.host).toBe(new URL(upstream.origin).host);
		for (const name of [
			"authorization",
			"cookie",
			"origin",
			"referer",
			"accept-encoding",
			"x-forwarded-proto",
		]) {
			expect(forwarded.headers[name]).toBeUndefined();
		}

		const external = await call(gateway.origin, "/api/external");
		expect(external.status).toBe(302);
		expect(external.headers.location).toBe("https://example.com/next");
	});

	it("captures the login token, rotates it, and clears it on logout", async () => {
		const seen: Array<{
			path: string | undefined;
			token: string | undefined;
		}> = [];
		let logins = 0;
		const upstream = await startUpstream(async (request, response) => {
			await readBody(request);
			seen.push({
				path: request.url,
				token: request.headers["x-xboct-token"] as string | undefined,
			});
			if (request.url === "/api/auth/login") {
				logins += 1;
				response.writeHead(200, {
					"content-type": "application/json",
					"set-cookie": "xboct_session=session; Path=/; HttpOnly",
				});
				response.end(
					JSON.stringify({
						ok: true,
						username: "alice",
						token: logins === 1 ? "token-one" : "token-two",
					}),
				);
				return;
			}
			if (request.url === "/api/auth/logout") {
				response.writeHead(200, { "content-type": "application/json" });
				response.end('{"ok":true}');
				return;
			}
			response.writeHead(200, { "content-type": "application/json" });
			response.end('{"ok":true}');
		});
		const secrets = new TestSecrets();
		const gateway = await startProxy(upstream.url, secrets);
		const key = sessionKey(upstream.origin);
		const postHeaders = {
			"content-type": "application/json",
			origin: gateway.origin,
		};

		const first = await call(gateway.origin, "/api/auth/login", {
			method: "POST",
			headers: postHeaders,
			body: '{"username":"alice","password":"secret"}',
		});
		expect(first.status).toBe(200);
		expect(first.headers["set-cookie"]).toBeUndefined();
		expect(JSON.parse(first.body.toString("utf8"))).toEqual({
			ok: true,
			username: "alice",
			token: "token-one",
		});
		expect(secrets.values.get(key)).toBe("token-one");

		const second = await call(gateway.origin, "/api/auth/login", {
			method: "POST",
			headers: postHeaders,
			body: '{"username":"alice","password":"secret"}',
		});
		expect(second.status).toBe(200);
		expect(secrets.values.get(key)).toBe("token-two");

		const profile = await call(gateway.origin, "/api/profile");
		expect(profile.status).toBe(200);

		const logout = await call(gateway.origin, "/api/auth/logout", {
			method: "POST",
			headers: postHeaders,
			body: "{}",
		});
		expect(logout.status).toBe(200);
		expect(secrets.values.has(key)).toBe(false);

		const afterLogout = await call(gateway.origin, "/api/profile");
		expect(afterLogout.status).toBe(200);

		expect(seen).toEqual([
			{ path: "/api/auth/login", token: undefined },
			{ path: "/api/auth/login", token: "token-one" },
			{ path: "/api/profile", token: "token-two" },
			{ path: "/api/auth/logout", token: "token-two" },
			{ path: "/api/profile", token: undefined },
		]);
	});

	it("keeps the session after a failed sign-in and clears it on a protected 401", async () => {
		const seen: Array<{
			path: string | undefined;
			token: string | undefined;
		}> = [];
		const upstream = await startUpstream(async (request, response) => {
			await readBody(request);
			seen.push({
				path: request.url,
				token: request.headers["x-xboct-token"] as string | undefined,
			});
			if (
				request.url === "/api/auth/login" ||
				request.url === "/api/protected"
			) {
				response.writeHead(401, {
					"content-type": "application/json",
				});
				response.end('{"error":"denied"}');
				return;
			}
			response.writeHead(200, { "content-type": "application/json" });
			response.end('{"ok":true}');
		});
		const secrets = new TestSecrets();
		const key = sessionKey(upstream.origin);
		secrets.values.set(key, "active-token");
		const gateway = await startProxy(upstream.url, secrets);

		const failedLogin = await call(gateway.origin, "/api/auth/login", {
			method: "POST",
			headers: { "content-type": "application/json" },
			body: '{"username":"alice","password":"wrong"}',
		});
		expect(failedLogin.status).toBe(401);
		expect(secrets.values.get(key)).toBe("active-token");

		const ok = await call(gateway.origin, "/api/ok");
		expect(ok.status).toBe(200);
		expect(secrets.values.get(key)).toBe("active-token");

		const denied = await call(gateway.origin, "/api/protected");
		expect(denied.status).toBe(401);
		expect(secrets.values.has(key)).toBe(false);

		const afterDenied = await call(gateway.origin, "/api/ok");
		expect(afterDenied.status).toBe(200);
		expect(seen).toEqual([
			{ path: "/api/auth/login", token: "active-token" },
			{ path: "/api/ok", token: "active-token" },
			{ path: "/api/protected", token: "active-token" },
			{ path: "/api/ok", token: undefined },
		]);
	});

	it("does not clear a newer token when an older request returns 401", async () => {
		let slowArrived: (() => void) | undefined;
		const slowSeen = new Promise<void>((resolve) => {
			slowArrived = resolve;
		});
		let releaseSlow: (() => void) | undefined;
		const slowGate = new Promise<void>((resolve) => {
			releaseSlow = resolve;
		});
		const profileTokens: Array<string | undefined> = [];
		const upstream = await startUpstream(async (request, response) => {
			await readBody(request);
			if (request.url === "/api/slow") {
				slowArrived?.();
				await slowGate;
				response.writeHead(401, {
					"content-type": "application/json",
				});
				response.end('{"error":"expired"}');
				return;
			}
			if (request.url === "/api/auth/login") {
				response.writeHead(200, {
					"content-type": "application/json",
				});
				response.end('{"ok":true,"token":"new-token"}');
				return;
			}
			profileTokens.push(
				request.headers["x-xboct-token"] as string | undefined,
			);
			response.writeHead(200, { "content-type": "application/json" });
			response.end('{"ok":true}');
		});
		const secrets = new TestSecrets();
		const key = sessionKey(upstream.origin);
		secrets.values.set(key, "old-token");
		const gateway = await startProxy(upstream.url, secrets);

		const slow = call(gateway.origin, "/api/slow");
		await slowSeen;

		const login = await call(gateway.origin, "/api/auth/login", {
			method: "POST",
			headers: { "content-type": "application/json" },
			body: "{}",
		});
		expect(login.status).toBe(200);
		expect(secrets.values.get(key)).toBe("new-token");

		releaseSlow?.();
		const expired = await slow;
		expect(expired.status).toBe(401);
		expect(secrets.values.get(key)).toBe("new-token");

		const profile = await call(gateway.origin, "/api/profile");
		expect(profile.status).toBe(200);
		expect(profileTokens).toEqual(["new-token"]);
	});

	it("reports a malformed sign-in response without storing a session", async () => {
		const seen: Array<string | undefined> = [];
		const upstream = await startUpstream(async (request, response) => {
			await readBody(request);
			if (request.url === "/api/auth/login") {
				response.writeHead(200, {
					"content-type": "application/json",
				});
				response.end('{"ok":true,"token":"not a token"}');
				return;
			}
			seen.push(request.headers["x-xboct-token"] as string | undefined);
			response.writeHead(200, { "content-type": "application/json" });
			response.end('{"ok":true}');
		});
		const secrets = new TestSecrets();
		const gateway = await startProxy(upstream.url, secrets);

		const login = await call(gateway.origin, "/api/auth/login", {
			method: "POST",
			headers: { "content-type": "application/json" },
			body: "{}",
		});
		expect(login.status).toBe(502);
		expect(secrets.values.size).toBe(0);

		const profile = await call(gateway.origin, "/api/profile");
		expect(profile.status).toBe(200);
		expect(seen).toEqual([undefined]);
	});

	it("reports a session storage failure without keeping a session", async () => {
		const seen: Array<string | undefined> = [];
		const upstream = await startUpstream(async (request, response) => {
			await readBody(request);
			if (request.url === "/api/auth/login") {
				response.writeHead(200, {
					"content-type": "application/json",
				});
				response.end('{"ok":true,"token":"fresh-token"}');
				return;
			}
			seen.push(request.headers["x-xboct-token"] as string | undefined);
			response.writeHead(200, { "content-type": "application/json" });
			response.end('{"ok":true}');
		});
		const secrets = new TestSecrets();
		secrets.failStore = true;
		const gateway = await startProxy(upstream.url, secrets);

		const login = await call(gateway.origin, "/api/auth/login", {
			method: "POST",
			headers: { "content-type": "application/json" },
			body: "{}",
		});
		expect(login.status).toBe(502);
		expect(secrets.values.size).toBe(0);

		const profile = await call(gateway.origin, "/api/profile");
		expect(profile.status).toBe(200);
		expect(seen).toEqual([undefined]);
	});

	it("keeps sessions separate per origin and forwards the server base path", async () => {
		const seenA: Array<{
			url: string | undefined;
			token: string | undefined;
		}> = [];
		let upstreamAOrigin = "";
		const upstreamA = await startUpstream(async (request, response) => {
			await readBody(request);
			seenA.push({
				url: request.url,
				token: request.headers["x-xboct-token"] as string | undefined,
			});
			response.writeHead(302, {
				location: `${upstreamAOrigin}/base/tasks?p=1`,
			});
			response.end();
		});
		upstreamAOrigin = upstreamA.origin;

		const seenB: Array<string | undefined> = [];
		const upstreamB = await startUpstream(async (request, response) => {
			await readBody(request);
			seenB.push(request.headers["x-xboct-token"] as string | undefined);
			response.writeHead(200);
			response.end("ok");
		});

		const secrets = new TestSecrets();
		secrets.values.set(sessionKey(upstreamA.origin), "token-a");
		secrets.values.set(sessionKey(upstreamB.origin), "token-b");
		const gatewayA = await startProxy(`${upstreamA.url}/base`, secrets);
		const gatewayB = await startProxy(upstreamB.url, secrets);

		const fromA = await call(gatewayA.origin, "/api/value?x=1");
		expect(fromA.status).toBe(302);
		expect(fromA.headers.location).toBe(`${gatewayA.origin}/tasks?p=1`);

		const fromB = await call(gatewayB.origin, "/api/value");
		expect(fromB.status).toBe(200);

		const againB = await call(gatewayB.origin, "/api/value");
		expect(againB.status).toBe(200);
		const againA = await call(gatewayA.origin, "/api/value");
		expect(againA.status).toBe(302);

		expect(seenA).toEqual([
			{ url: "/base/api/value?x=1", token: "token-a" },
			{ url: "/base/api/value", token: "token-a" },
		]);
		expect(seenB).toEqual(["token-b", "token-b"]);
	});

	it("streams server-sent events before the upstream response ends", async () => {
		let release: (() => void) | undefined;
		const gate = new Promise<void>((resolve) => {
			release = resolve;
		});
		const upstream = await startUpstream(async (request, response) => {
			if (request.url !== "/api/events") {
				response.writeHead(404);
				response.end();
				return;
			}
			response.writeHead(200, {
				"cache-control": "no-cache",
				"content-type": "text/event-stream",
			});
			response.flushHeaders();
			response.write("data: first\n\n");
			await gate;
			response.end("data: second\n\n");
		});
		const gateway = await startProxy(upstream.url, new TestSecrets());

		let streamedFirst = false;
		const result = await new Promise<{
			headers: IncomingHttpHeaders;
			body: Buffer;
		}>((resolve, reject) => {
			const request = httpRequest(
				{
					hostname: "127.0.0.1",
					port: new URL(gateway.origin).port,
					path: "/api/events",
					agent: false,
				},
				(response) => {
					const chunks: Buffer[] = [];
					response.on("data", (chunk: Buffer) => {
						chunks.push(chunk);
						if (chunk.includes("data: first")) {
							streamedFirst = true;
							release?.();
						}
					});
					response.on("error", reject);
					response.on("end", () => {
						resolve({
							headers: response.headers,
							body: Buffer.concat(chunks),
						});
					});
				},
			);
			request.on("error", reject);
			request.end();
		});

		expect(streamedFirst).toBe(true);
		expect(result.headers["content-type"]).toBe("text/event-stream");
		expect(result.body.toString("utf8")).toBe(
			"data: first\n\ndata: second\n\n",
		);
	});

	it("forwards large binary bodies unchanged", async () => {
		const upstream = await startUpstream(async (request, response) => {
			const body = await readBody(request);
			response.writeHead(200, {
				"content-type": "application/octet-stream",
				"content-length": String(body.byteLength),
			});
			response.end(body);
		});
		const gateway = await startProxy(upstream.url, new TestSecrets());
		const payload = Buffer.alloc(256 * 1024);
		for (let index = 0; index < payload.length; index += 1) {
			payload[index] = index % 251;
		}

		const result = await call(gateway.origin, "/api/upload", {
			method: "POST",
			headers: { "content-type": "application/octet-stream" },
			body: payload,
		});

		expect(result.status).toBe(200);
		expect(result.body.equals(payload)).toBe(true);
	});

	it("rejects foreign hosts and origins and absolute request targets", async () => {
		let hits = 0;
		const upstream = await startUpstream(async (_request, response) => {
			hits += 1;
			response.writeHead(200);
			response.end("ok");
		});
		const gateway = await startProxy(upstream.url, new TestSecrets());

		const wrongHost = await call(gateway.origin, "/api/health", {
			headers: { host: "evil.example" },
		});
		expect(wrongHost.status).toBe(403);

		const wrongOrigin = await call(gateway.origin, "/api/health", {
			headers: { origin: "http://evil.example" },
		});
		expect(wrongOrigin.status).toBe(403);

		const absolute = await call(gateway.origin, "http://evil.example/steal");
		expect(absolute.status).toBe(400);

		const doubleSlash = await call(gateway.origin, "//evil.example/steal");
		expect(doubleSlash.status).toBe(400);

		expect(hits).toBe(0);
	});

	it("closes active streams and stops listening when closed", async () => {
		let firstData: (() => void) | undefined;
		const dataReady = new Promise<void>((resolve) => {
			firstData = resolve;
		});
		let upstreamClosed: (() => void) | undefined;
		const closedUpstream = new Promise<void>((resolve) => {
			upstreamClosed = resolve;
		});
		const upstream = await startUpstream((request, response) => {
			if (request.url !== "/api/events") {
				response.writeHead(404);
				response.end();
				return;
			}
			response.on("close", () => upstreamClosed?.());
			response.writeHead(200, {
				"content-type": "text/event-stream",
			});
			response.flushHeaders();
			response.write("data: hello\n\n");
		});
		const gateway = await startProxy(upstream.url, new TestSecrets());

		const clientClosed = new Promise<void>((resolve) => {
			const request = httpRequest(
				{
					hostname: "127.0.0.1",
					port: new URL(gateway.origin).port,
					path: "/api/events",
					agent: false,
				},
				(response) => {
					response.on("data", () => firstData?.());
					response.on("close", () => resolve());
					response.on("error", () => resolve());
				},
			);
			request.on("error", () => resolve());
			request.end();
		});

		await dataReady;
		await gateway.close();
		await clientClosed;
		await closedUpstream;

		await expect(call(gateway.origin, "/api/health")).rejects.toThrow();
	});
});
