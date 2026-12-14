import type { operations } from "./schema.d.ts";

export type Body<K extends keyof operations> = operations[K] extends {
	requestBody: { content: { "application/json": infer B } };
}
	? B
	: never;

export type Reply<K extends keyof operations> =
	operations[K]["responses"][200]["content"]["application/json"];
