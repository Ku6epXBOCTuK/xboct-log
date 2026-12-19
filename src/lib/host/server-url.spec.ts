import { describe, expect, it } from "vitest";
import { canonicalPageUrl, displayUrl } from "./server-url.ts";

const ORIGIN = "https://tracker.example";
const PROXY = "http://127.0.0.1:51234";

describe("server URLs", () => {
	it("resolves relative links against the canonical server page", () => {
		const page = canonicalPageUrl(ORIGIN, "/tasks/LOG-42", "?theme=dark");
		expect(page.href).toBe("https://tracker.example/tasks/LOG-42?theme=dark");
		expect(new URL("./docs/notes.md", page).href).toBe(
			"https://tracker.example/tasks/docs/notes.md",
		);
		expect(new URL("https://tracker.example/tasks/LOG-7", page).href).toBe(
			"https://tracker.example/tasks/LOG-7",
		);
	});

	it("keeps same-server resources on the page origin", () => {
		const media = new URL(`${ORIGIN}/media/abc`, ORIGIN);
		expect(displayUrl(ORIGIN, media)).toBe("/media/abc");
	});

	it("keeps external resources absolute", () => {
		const external = new URL("https://cdn.example/image.png", PROXY);
		expect(displayUrl(ORIGIN, external)).toBe("https://cdn.example/image.png");
	});
});
