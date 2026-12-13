import { describe, expect, it, vi } from "vitest";

const { goTo } = vi.hoisted(() => ({ goTo: vi.fn() }));
vi.mock("$app/navigation", () => ({ goto: goTo }));

import {
	gotoStable,
	parseStableUri,
	stableHref,
} from "#lib/navigation/stable-uri.ts";

describe("parseStableUri", () => {
	it("reads a task uri", () => {
		expect(parseStableUri("xboctlog://task/9779173A/7")).toEqual({
			kind: "task",
			projectId: "9779173A",
			number: 7,
		});
	});

	it("reads a document uri", () => {
		expect(parseStableUri("xboctlog://document/inbox/1")).toEqual({
			kind: "document",
			projectId: "inbox",
			number: 1,
		});
	});

	it("rejects other schemes, kinds and numbers", () => {
		expect(parseStableUri("https://example.com/task/9779173A/7")).toBeNull();
		expect(parseStableUri("xboctlog://plan/9779173A/7")).toBeNull();
		expect(parseStableUri("xboctlog://task/9779173A/0")).toBeNull();
		expect(parseStableUri("9779173A-7")).toBeNull();
	});
});

describe("stableHref", () => {
	it("maps a task uri to its stable task path", () => {
		expect(stableHref("xboctlog://task/9779173A/7")).toBe("/tasks/9779173A-7");
	});

	it("maps a document uri to its stable document path", () => {
		expect(stableHref("xboctlog://document/9779173A/1")).toBe(
			"/documents/project/9779173A/9779173A-DOC-1",
		);
	});
});

describe("gotoStable", () => {
	it("navigates to the resolved task path from the uri", () => {
		void gotoStable("xboctlog://task/9779173A/7");
		expect(goTo).toHaveBeenCalledWith("/tasks/9779173A-7");
	});

	it("does nothing for a non-stable link", () => {
		goTo.mockClear();
		expect(gotoStable("/tasks/LOG-7")).toBeNull();
		expect(goTo).not.toHaveBeenCalled();
	});
});
