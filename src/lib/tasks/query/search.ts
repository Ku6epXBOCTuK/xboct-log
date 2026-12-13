import { isTaskId } from "#lib/tasks/route.ts";

export type SearchTerm =
	| { kind: "number"; number: number }
	| { kind: "id"; id: string }
	| { kind: "text"; text: string };

const DIGITS = /^\d+$/;

function tokenize(input: string): string[] {
	const tokens: string[] = [];
	let current = "";
	let quoted = false;

	for (const char of input) {
		if (char === '"') {
			quoted = !quoted;
			continue;
		}
		if (!quoted && /\s/.test(char)) {
			if (current !== "") tokens.push(current);
			current = "";
			continue;
		}
		current += char;
	}

	if (current !== "") tokens.push(current);

	return tokens;
}

function parseTerm(token: string): SearchTerm | null {
	const exact = token.startsWith("=");
	const value = (exact ? token.slice(1) : token).trim();

	if (value === "") return null;

	if (exact) {
		if (DIGITS.test(value)) return { kind: "number", number: Number(value) };
		if (isTaskId(value)) return { kind: "id", id: value.toUpperCase() };
	}

	return { kind: "text", text: value.toLowerCase() };
}

export function parseSearchQuery(input: string): SearchTerm[] {
	return tokenize(input)
		.map(parseTerm)
		.filter((term): term is SearchTerm => term !== null);
}
