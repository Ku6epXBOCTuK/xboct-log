import type { ApiOperation } from "./enums.ts";
import type { operations } from "./schema.d.ts";

export type Body<K extends ApiOperation> =
	operations[K]["requestBody"]["content"]["application/json"];

export type Reply<K extends ApiOperation> =
	operations[K]["responses"][200]["content"]["application/json"];
