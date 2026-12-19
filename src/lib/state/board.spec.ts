import { describe, expect, it, vi } from "vitest";

vi.stubGlobal("window", {
	localStorage: {
		getItem: vi.fn(() => null),
		setItem: vi.fn(),
	},
});
vi.stubGlobal(
	"fetch",
	vi.fn(() => new Promise(() => {})),
);

vi.mock("$app/state", () => ({
	page: { url: new URL("http://localhost/tasks") },
}));
vi.mock("$app/navigation", () => ({ goto: vi.fn() }));
vi.mock("$app/paths", () => ({ resolve: (path: string) => path }));

const { createBoard } = await import("#lib/state/board.svelte.ts");

describe("board ownership", () => {
	it("keeps two boards in one process isolated", () => {
		const first = createBoard({
			project: null,
			theme: null,
			origin: "http://localhost",
		});
		const second = createBoard({
			project: null,
			theme: null,
			origin: "http://localhost",
		});

		const a = first.data.cell("probe", "first");
		const b = second.data.cell("probe", "second");
		expect(a.value).toBe("first");
		expect(b.value).toBe("second");
		a.set("changed");
		expect(b.value).toBe("second");
		expect(first.data).not.toBe(second.data);

		first.views.plans.current.selectedId = "PL-1";
		expect(second.views.plans.current.selectedId).toBeNull();

		first.dispose();
		expect(() => first.dispose()).not.toThrow();
		expect(a.value).toBe("changed");
		second.dispose();
		expect(first.origin).toBe("http://localhost");
	});
});
