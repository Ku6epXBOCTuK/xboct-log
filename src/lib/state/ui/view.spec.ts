import { describe, expect, it } from "vitest";
import { createViewState, DEFAULT_PLAN_VIEW } from "./view.svelte.ts";

describe("view state", () => {
	it("keeps two views isolated and resets within its own view", () => {
		const first = createViewState(DEFAULT_PLAN_VIEW);
		const second = createViewState(DEFAULT_PLAN_VIEW);

		first.current.statusFilter = "closed";
		first.current.selectedId = "PL-1";

		expect(second.current.statusFilter).toBe("active");
		expect(second.current.selectedId).toBeNull();

		first.reset();

		expect(first.current.statusFilter).toBe("active");
		expect(first.current.selectedId).toBeNull();
	});
});
