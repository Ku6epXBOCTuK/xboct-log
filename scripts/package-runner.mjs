import { execFileSync } from "node:child_process";

export function run(command, args, cwd, options = {}) {
	execFileSync(command, args, {
		cwd,
		stdio: "inherit",
		shell:
			process.platform === "win32" &&
			(command === "pnpm" || command === "npm" || command === "npx"),
		...options,
	});
}
