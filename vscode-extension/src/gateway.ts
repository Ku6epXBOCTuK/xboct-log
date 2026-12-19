import {
	type ClientRequest,
	createServer,
	Agent as HttpAgent,
	request as httpRequest,
	type IncomingHttpHeaders,
	type IncomingMessage,
	type OutgoingHttpHeaders,
	type RequestOptions,
	type ServerResponse,
} from "node:http";
import { Agent as HttpsAgent, request as httpsRequest } from "node:https";
import {
	isSessionToken,
	OriginSession,
	type SecretStorage,
	type SessionState,
} from "./session";

const TOKEN_HEADER = "x-xboct-token";
const MAX_LOGIN_RESPONSE_BYTES = 64 * 1024;
const HOP_BY_HOP_HEADERS = new Set([
	"connection",
	"keep-alive",
	"proxy-authenticate",
	"proxy-authorization",
	"te",
	"trailer",
	"transfer-encoding",
	"upgrade",
]);
const STRIPPED_REQUEST_HEADERS = new Set([
	"host",
	"cookie",
	"authorization",
	"x-xboct-token",
	"origin",
	"referer",
	"accept-encoding",
	"expect",
	"forwarded",
	"x-real-ip",
]);

interface Upstream {
	readonly url: URL;
	readonly origin: string;
	readonly basePath: string;
}

export interface GatewayOptions {
	readonly serverUrl: string;
	readonly secrets: SecretStorage;
}

export interface StartedGateway {
	readonly origin: string;
	readonly serverUrl: string;
	close(): Promise<void>;
}

function parseUpstream(serverUrl: string): Upstream {
	const url = new URL(serverUrl);
	if (url.protocol !== "http:" && url.protocol !== "https:") {
		throw new Error("The server URL must use http or https.");
	}
	if (url.username !== "" || url.password !== "") {
		throw new Error("The server URL must not contain credentials.");
	}
	if (url.search !== "" || url.hash !== "") {
		throw new Error("The server URL must not contain a query or a fragment.");
	}
	const basePath = url.pathname === "/" ? "" : url.pathname.replace(/\/+$/, "");
	return { url, origin: url.origin, basePath };
}

function isStrippedRequestHeader(name: string): boolean {
	const lower = name.toLowerCase();
	return (
		STRIPPED_REQUEST_HEADERS.has(lower) ||
		HOP_BY_HOP_HEADERS.has(lower) ||
		lower.startsWith("x-forwarded-")
	);
}

function requestHeaders(
	incoming: IncomingHttpHeaders,
	token: string | null,
): OutgoingHttpHeaders {
	const headers: OutgoingHttpHeaders = {};
	for (const [name, value] of Object.entries(incoming)) {
		if (value === undefined || isStrippedRequestHeader(name)) continue;
		headers[name.toLowerCase()] = value;
	}
	if (token !== null) headers[TOKEN_HEADER] = token;
	return headers;
}

function stripBase(pathname: string, basePath: string): string {
	if (basePath === "") return pathname;
	if (pathname === basePath) return "/";
	if (pathname.startsWith(`${basePath}/`)) {
		return pathname.slice(basePath.length);
	}
	return pathname;
}

function rewriteLocation(
	value: string,
	upstream: Upstream,
	proxyOrigin: string,
): string {
	if (value.startsWith("//")) return value;
	if (value.startsWith("/")) {
		const parsed = new URL(value, upstream.origin);
		return `${stripBase(parsed.pathname, upstream.basePath)}${parsed.search}${parsed.hash}`;
	}
	if (!/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(value)) return value;
	try {
		const parsed = new URL(value);
		if (parsed.origin !== upstream.origin) return value;
		return `${proxyOrigin}${stripBase(parsed.pathname, upstream.basePath)}${parsed.search}${parsed.hash}`;
	} catch {
		return value;
	}
}

function connectionTokens(rawHeaders: string[]): Set<string> {
	const tokens = new Set<string>();
	for (let index = 0; index + 1 < rawHeaders.length; index += 2) {
		const name = rawHeaders[index];
		const value = rawHeaders[index + 1];
		if (name?.toLowerCase() !== "connection" || value === undefined) {
			continue;
		}
		for (const token of value.split(",")) {
			const name = token.trim().toLowerCase();
			if (name !== "") tokens.add(name);
		}
	}
	return tokens;
}

function appendHeader(
	headers: OutgoingHttpHeaders,
	name: string,
	value: string,
): void {
	const existing = headers[name];
	if (existing === undefined) {
		headers[name] = value;
	} else if (Array.isArray(existing)) {
		existing.push(value);
	} else {
		headers[name] = [String(existing), value];
	}
}

function responseHeaders(
	response: IncomingMessage,
	upstream: Upstream,
	proxyOrigin: string,
	dropLength: boolean,
): OutgoingHttpHeaders {
	const raw = response.rawHeaders;
	const connection = connectionTokens(raw);
	const headers: OutgoingHttpHeaders = {};
	for (let index = 0; index + 1 < raw.length; index += 2) {
		const name = raw[index]?.toLowerCase();
		const value = raw[index + 1];
		if (name === undefined || value === undefined) continue;
		if (
			name === "set-cookie" ||
			HOP_BY_HOP_HEADERS.has(name) ||
			connection.has(name)
		) {
			continue;
		}
		if (dropLength && name === "content-length") continue;
		const rewritten =
			name === "location"
				? rewriteLocation(value, upstream, proxyOrigin)
				: value;
		appendHeader(headers, name, rewritten);
	}
	return headers;
}

function sendText(
	response: ServerResponse,
	status: number,
	message: string,
): void {
	if (response.destroyed || response.writableEnded) return;
	if (response.headersSent) {
		response.destroy();
		return;
	}
	response.writeHead(status, {
		"cache-control": "no-store",
		"content-length": Buffer.byteLength(message),
		"content-type": "text/plain; charset=utf-8",
		"x-content-type-options": "nosniff",
	});
	response.end(message);
}

function rejectRequest(
	request: IncomingMessage,
	response: ServerResponse,
	status: number,
	message: string,
): void {
	request.resume();
	sendText(response, status, message);
}

async function readBody(
	stream: IncomingMessage,
	limit: number,
): Promise<Buffer> {
	const chunks: Buffer[] = [];
	let size = 0;
	for await (const chunk of stream) {
		const buffer = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
		size += buffer.byteLength;
		if (size > limit) {
			stream.destroy();
			throw new Error("The server response is too large.");
		}
		chunks.push(buffer);
	}
	return Buffer.concat(chunks, size);
}

function parseLoginToken(body: Buffer): string {
	let payload: unknown;
	try {
		payload = JSON.parse(body.toString("utf8"));
	} catch {
		throw new Error("The sign-in response is not valid JSON.");
	}
	if (typeof payload !== "object" || payload === null) {
		throw new Error("The sign-in response is not an object.");
	}
	const record = payload as Record<string, unknown>;
	if (
		record.ok !== true ||
		typeof record.token !== "string" ||
		!isSessionToken(record.token)
	) {
		throw new Error("The sign-in response has no valid session token.");
	}
	return record.token;
}

export async function startGateway(
	options: GatewayOptions,
): Promise<StartedGateway> {
	const upstream = parseUpstream(options.serverUrl);
	const session = new OriginSession(options.secrets, upstream.origin);
	const httpAgent = new HttpAgent({ keepAlive: true });
	const httpsAgent = new HttpsAgent({ keepAlive: true });
	const active = new Set<ClientRequest>();
	let closing = false;
	let proxyOrigin = "";
	let expectedHost = "";
	let closed: Promise<void> | undefined;

	async function handle(
		request: IncomingMessage,
		response: ServerResponse,
	): Promise<void> {
		if (request.headers.host !== expectedHost) {
			rejectRequest(request, response, 403, "Forbidden host.");
			return;
		}
		const origin = request.headers.origin;
		if (origin !== undefined && origin !== proxyOrigin) {
			rejectRequest(request, response, 403, "Forbidden origin.");
			return;
		}
		const rawPath = request.url;
		if (
			rawPath === undefined ||
			!rawPath.startsWith("/") ||
			rawPath.startsWith("//")
		) {
			rejectRequest(request, response, 400, "Invalid request target.");
			return;
		}

		let state: SessionState;
		try {
			state = await session.current();
		} catch {
			rejectRequest(
				request,
				response,
				502,
				"The stored session could not be read.",
			);
			return;
		}
		const token = state.kind === "signed-in" ? state.token : null;
		await forward(request, response, rawPath, token);
	}

	async function forward(
		request: IncomingMessage,
		response: ServerResponse,
		rawPath: string,
		token: string | null,
	): Promise<void> {
		const pathname = rawPath.split("?", 1)[0] ?? "";
		const login = request.method === "POST" && pathname === "/api/auth/login";
		const logout = request.method === "POST" && pathname === "/api/auth/logout";
		const requestOptions: RequestOptions = {
			protocol: upstream.url.protocol,
			hostname: upstream.url.hostname,
			port: upstream.url.port === "" ? undefined : Number(upstream.url.port),
			path: `${upstream.basePath}${rawPath}`,
			method: request.method,
			headers: requestHeaders(request.headers, token),
			agent: upstream.url.protocol === "https:" ? httpsAgent : httpAgent,
		};
		let upstreamRequest: ClientRequest;
		try {
			upstreamRequest =
				upstream.url.protocol === "https:"
					? httpsRequest(requestOptions)
					: httpRequest(requestOptions);
		} catch {
			rejectRequest(
				request,
				response,
				502,
				"The request to the server could not be created.",
			);
			return;
		}
		active.add(upstreamRequest);
		upstreamRequest.on("close", () => active.delete(upstreamRequest));
		upstreamRequest.on("error", () => {
			if (closing || response.destroyed || response.writableEnded) return;
			if (!response.headersSent) {
				sendText(response, 502, "The server did not respond.");
			} else {
				response.destroy();
			}
		});
		upstreamRequest.on("response", (upstreamResponse) => {
			void handleUpstreamResponse(
				upstreamResponse,
				response,
				login,
				logout,
				token,
			).catch(() => {
				upstreamResponse.destroy();
				if (response.destroyed || response.writableEnded) return;
				if (!response.headersSent) {
					sendText(response, 502, "The server response failed.");
				} else {
					response.destroy();
				}
			});
		});
		request.on("error", () => upstreamRequest.destroy());
		response.on("close", () => {
			if (!response.writableEnded) upstreamRequest.destroy();
		});
		request.pipe(upstreamRequest);
	}

	async function handleUpstreamResponse(
		upstreamResponse: IncomingMessage,
		response: ServerResponse,
		login: boolean,
		logout: boolean,
		token: string | null,
	): Promise<void> {
		const status = upstreamResponse.statusCode ?? 502;
		const success = status >= 200 && status < 300;

		if (login && success) {
			let body: Buffer;
			try {
				body = await readBody(upstreamResponse, MAX_LOGIN_RESPONSE_BYTES);
			} catch {
				sendText(
					response,
					502,
					"The server sign-in response could not be read.",
				);
				return;
			}
			let sessionToken: string;
			try {
				sessionToken = parseLoginToken(body);
			} catch {
				sendText(
					response,
					502,
					"The server returned an invalid sign-in response.",
				);
				return;
			}
			try {
				await session.signIn(sessionToken);
			} catch {
				sendText(response, 502, "The session could not be stored.");
				return;
			}
			if (response.destroyed) return;
			const headers = responseHeaders(
				upstreamResponse,
				upstream,
				proxyOrigin,
				true,
			);
			delete headers["content-encoding"];
			headers["content-length"] = String(body.byteLength);
			response.writeHead(status, headers);
			response.end(body);
			return;
		}

		if (logout && success) {
			if (token !== null) await session.signOut(token);
		} else if (status === 401 && !login) {
			if (token !== null) await session.signOut(token);
		}
		if (response.destroyed) {
			upstreamResponse.destroy();
			return;
		}
		const headers = responseHeaders(
			upstreamResponse,
			upstream,
			proxyOrigin,
			false,
		);
		response.writeHead(status, headers);
		upstreamResponse.on("error", () => {
			if (!response.writableEnded) response.destroy();
		});
		response.on("close", () => {
			if (!response.writableEnded) upstreamResponse.destroy();
		});
		upstreamResponse.pipe(response);
	}

	const server = createServer((request, response) => {
		void handle(request, response).catch(() => {
			rejectRequest(request, response, 502, "The local board gateway failed.");
		});
	});

	await new Promise<void>((resolve, reject) => {
		const onError = (error: Error) => {
			server.off("listening", onListening);
			reject(error);
		};
		const onListening = () => {
			server.off("error", onError);
			resolve();
		};
		server.once("error", onError);
		server.once("listening", onListening);
		server.listen(0, "127.0.0.1");
	});
	const address = server.address();
	if (address === null || typeof address === "string") {
		httpAgent.destroy();
		httpsAgent.destroy();
		await new Promise<void>((resolve) => server.close(() => resolve()));
		throw new Error("The local board gateway has no port.");
	}
	proxyOrigin = `http://127.0.0.1:${address.port}`;
	expectedHost = `127.0.0.1:${address.port}`;

	return {
		origin: proxyOrigin,
		serverUrl: options.serverUrl,
		close(): Promise<void> {
			if (closed !== undefined) return closed;
			closing = true;
			for (const request of active) request.destroy();
			httpAgent.destroy();
			httpsAgent.destroy();
			closed = new Promise<void>((resolve, reject) => {
				server.close((error) => {
					if (error !== undefined) reject(error);
					else resolve();
				});
				server.closeAllConnections();
			});
			return closed;
		},
	};
}
