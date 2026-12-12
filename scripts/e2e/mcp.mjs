import { runSuite } from "./lib/suite.mjs";
import * as documents from "./scenarios/documents.mjs";
import * as files from "./scenarios/files.mjs";
import * as insights from "./scenarios/insights.mjs";
import * as lifecycle from "./scenarios/lifecycle.mjs";
import * as plans from "./scenarios/plans.mjs";
import * as setup from "./scenarios/setup.mjs";
import * as surfaces from "./scenarios/surfaces.mjs";
import * as tasks from "./scenarios/tasks.mjs";

await runSuite({
	port: Number(process.env.E2E_MCP_PORT ?? 47281),
	scenarios: [
		setup,
		tasks,
		plans,
		documents,
		insights,
		files,
		lifecycle,
		surfaces,
	],
});
