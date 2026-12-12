import path from "node:path";
import js from "@eslint/js";
import { defineConfig, includeIgnoreFile } from "eslint/config";
import formattingRulesOff from "eslint-config-prettier";
import svelte from "eslint-plugin-svelte";
import globals from "globals";
import ts from "typescript-eslint";

const gitignorePath = path.resolve(import.meta.dirname, ".gitignore");

export default defineConfig(
	includeIgnoreFile(gitignorePath),
	{ ignores: ["vscode-extension/out/**"] },
	js.configs.recommended,
	ts.configs.recommended,
	svelte.configs.recommended,
	formattingRulesOff,
	svelte.configs.prettier,
	{
		languageOptions: { globals: { ...globals.browser, ...globals.node } },
		rules: {
			"no-undef": "off",
			"@typescript-eslint/no-unused-vars": [
				"error",
				{
					argsIgnorePattern: "^_",
					varsIgnorePattern: "^_",
					caughtErrorsIgnorePattern: "^_",
				},
			],
		},
	},
	{
		files: ["**/*.svelte", "**/*.svelte.ts", "**/*.svelte.js"],
		languageOptions: {
			parserOptions: {
				projectService: true,
				extraFileExtensions: [".svelte"],
				parser: ts.parser,
			},
		},
	},
	{
		files: ["src/lib/api/**/*.ts", "src/lib/types.ts"],
		rules: {
			"no-restricted-syntax": [
				"error",
				{
					selector: "TSInterfaceDeclaration",
					message:
						"DTOs must be derived from the generated contract via Body, Reply or components.",
				},
				{
					selector: "TSTypeAliasDeclaration > TSTypeLiteral",
					message:
						"DTOs must be derived from the generated contract via Body, Reply or components.",
				},
				{
					selector: "TSTypeAnnotation > TSTypeLiteral",
					message: "Inputs must use Body<op> from the generated contract.",
				},
			],
		},
	},
	{
		files: ["src/lib/api/**/*.ts"],
		rules: {
			"no-restricted-syntax": [
				"error",
				{
					selector: "Literal[value=/^\\/api\\//]",
					message:
						"API paths must come from apiPath() and the generated contract.",
				},
			],
		},
	},
);
