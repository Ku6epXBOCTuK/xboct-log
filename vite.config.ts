import { execSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import adapterStatic from "@sveltejs/adapter-static";
import { sveltekit } from "@sveltejs/kit/vite";
import Icons from "unplugin-icons/vite";
import { defineConfig } from "vitest/config";

const productConfig = JSON.parse(
	readFileSync(join(process.cwd(), "product.config.json"), "utf8"),
) as {
	host: string;
	devPort: number;
	vitePort: number;
	productPort: number;
	productUrl: string;
	productDataDirName: string;
};

// NOTE: svelte-check loads this config in development mode too, so the target
// cannot throw when XBOCT_LOG_DEV_PORT is unset; the proxy only matters under
// pnpm dev, which sets the port of the server it starts.
const RUST_DEV_SERVER = `http://${productConfig.host}:${process.env.XBOCT_LOG_DEV_PORT ?? String(productConfig.devPort)}`;

function buildVersion(): string {
	try {
		return execSync("git rev-parse HEAD", {
			stdio: ["ignore", "pipe", "ignore"],
		})
			.toString()
			.trim();
	} catch {
		// NOTE: version.name only has to differ between builds, so a timestamp is
		// enough when the build runs outside a git checkout.
		return Date.now().toString();
	}
}

export default defineConfig(() => {
	return {
		plugins: [
			sveltekit({
				compilerOptions: {
					runes: ({ filename }) =>
						filename.split(/[/\\]/).includes("node_modules") ? undefined : true,
					experimental: { async: true },
				},
				adapter: adapterStatic({ fallback: "index.html" }),
				version: { name: buildVersion(), pollInterval: 60_000 },
			}),
			Icons({ compiler: "svelte" }),
		],
		resolve: {
			// NOTE: the ui kit is a pnpm link outside the project; without this the
			// kit would pull its own copy of svelte and break runes at runtime.
			dedupe: ["svelte"],
		},
		optimizeDeps: {
			// NOTE: vite-plugin-svelte prebundles .svelte.ts without stripping types
			// (sveltejs/vite-plugin-svelte#1396), and the kit ships TS sources.
			exclude: ["@ku6epxboctuk/ui-kit"],
		},
		server: {
			proxy: {
				"/api": { target: RUST_DEV_SERVER, changeOrigin: true },
				"/media": { target: RUST_DEV_SERVER, changeOrigin: true },
				"/deleted/media": { target: RUST_DEV_SERVER, changeOrigin: true },
				"/mcp": { target: RUST_DEV_SERVER, changeOrigin: true },
			},
			fs: {
				allow: [".", join(process.cwd(), "..", "..", "ui-kit")],
			},
		},
		test: {
			// NOTE: the shuffled order catches tests that only pass because a
			// previous one left rows, files or env behind; the seed makes a
			// failing run reproducible.
			sequence: { shuffle: true, seed: 1234 },
			expect: { requireAssertions: true },
			projects: [
				{
					extends: "./vite.config.ts",
					test: {
						name: "server",
						environment: "node",
						testTimeout: 15_000,
						include: ["src/**/*.{test,spec}.{js,ts}"],
						exclude: ["src/**/*.svelte.{test,spec}.{js,ts}"],
					},
				},
				{
					test: {
						name: "scripts",
						environment: "node",
						expect: { requireAssertions: true },
						include: ["scripts/**/*.{test,spec}.{js,mjs,ts}"],
					},
				},
				{
					define: {
						__DEBUG_LOGS__: false,
						__PRODUCT_DEFAULT_SERVER_URL__: JSON.stringify(
							productConfig.productUrl,
						),
						__PRODUCT_PORT__: JSON.stringify(String(productConfig.productPort)),
					},
					test: {
						name: "extension",
						environment: "node",
						expect: { requireAssertions: true },
						include: ["vscode-extension/src/**/*.{test,spec}.{js,ts}"],
					},
				},
			],
		},
	};
});
