import type { operations } from "./schema.d.ts";

type JsonBodyOperation = {
	[K in keyof operations]: operations[K] extends {
		requestBody: { content: { "application/json": unknown } };
	}
		? K
		: never;
}[keyof operations];

export type Body<K extends JsonBodyOperation> =
	operations[K]["requestBody"]["content"]["application/json"];

type JsonReplyOperation = {
	[K in keyof operations]: operations[K] extends {
		responses: { 200: { content: { "application/json": unknown } } };
	}
		? K
		: never;
}[keyof operations];

export type Reply<K extends JsonReplyOperation> =
	operations[K]["responses"][200]["content"]["application/json"];
