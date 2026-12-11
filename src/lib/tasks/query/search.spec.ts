import { describe, expect, it } from "vitest";
import { parseSearchQuery } from "./search";

describe("parseSearchQuery", () => {
	it("reads a bare number as an exact number", () => {
		expect(parseSearchQuery("=29")).toEqual([{ kind: "number", number: 29 }]);
	});

	it("drops leading zeros of an exact number", () => {
		expect(parseSearchQuery("=029")).toEqual([{ kind: "number", number: 29 }]);
	});

	it("reads an exact id case-insensitively", () => {
		expect(parseSearchQuery("=log-29")).toEqual([{ kind: "id", id: "LOG-29" }]);
	});

	it("falls back to text when the exact value is neither number nor id", () => {
		expect(parseSearchQuery("=add")).toEqual([{ kind: "text", text: "add" }]);
	});

	it("splits several queries on whitespace", () => {
		expect(parseSearchQuery("129 130 =25")).toEqual([
			{ kind: "text", text: "129" },
			{ kind: "text", text: "130" },
			{ kind: "number", number: 25 },
		]);
	});

	it("keeps a quoted phrase in one term", () => {
		expect(parseSearchQuery('"add button"')).toEqual([
			{ kind: "text", text: "add button" },
		]);
	});

	it("treats an unterminated quote as the rest of the query", () => {
		expect(parseSearchQuery('"add but')).toEqual([
			{ kind: "text", text: "add but" },
		]);
	});

	it("ignores blank input and a lonely operator", () => {
		expect(parseSearchQuery("   ")).toEqual([]);
		expect(parseSearchQuery("=")).toEqual([]);
		expect(parseSearchQuery('""')).toEqual([]);
	});
});
