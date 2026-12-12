import { describe, expect, it, vi } from "vitest";
import {
	blankTaskDraft,
	type TaskFieldValues,
	type taskCreatePayload,
} from "#lib/tasks/fields/fields.ts";
import {
	emptyLinkDraft,
	type TaskLinkDraft,
} from "#lib/tasks/relations/links.ts";
import {
	createTaskSubmission,
	type SubmissionOptions,
	type SubmissionTasks,
} from "./submission.svelte.ts";

vi.mock("#lib/tasks/attachments/attachments.ts", () => ({
	fileToBase64: async () => "aGVsbG8=",
}));

function setup(extra: { keepOpen?: boolean; createFails?: boolean } = {}) {
	const log: string[] = [];
	let sent: ReturnType<typeof taskCreatePayload> | undefined;
	const values: TaskFieldValues = blankTaskDraft(
		{ epicId: null, scopeId: null },
		[],
	);
	values.project_id = "SPA";
	const links: TaskLinkDraft = {
		...emptyLinkDraft(),
		relates_to: ["LOG-9"],
	};
	const files = [{ name: "a.txt" }] as unknown as File[];
	const tasks: SubmissionTasks = {
		create: vi.fn(async (input: ReturnType<typeof taskCreatePayload>) => {
			log.push("create");
			sent = input;
			if (extra.createFails) throw new Error("creation failed");
			return {
				id: "LOG-1",
				title: "new task",
				attachments: [{ id: "ATT-1" }],
			};
		}),
		bumpAttachments: vi.fn(() => log.push("bump")),
	};
	const options: SubmissionOptions = {
		tasks,
		attachments: {
			files,
			clear: () => log.push("clear"),
		},
		values: () => values,
		title: () => "new task",
		links: () => links,
		draftStore: {
			setLast: () => log.push("setLast"),
			clearDraft: () => log.push("clearDraft"),
		},
		keepOpen: () => extra.keepOpen ?? false,
		onClose: () => log.push("close"),
		onOpen: vi.fn(),
		reset: () => log.push("reset"),
	};
	return { submission: createTaskSubmission(options), log, sent: () => sent };
}

describe("task submission", () => {
	it("sends files and links with the single create call", async () => {
		const { submission, log, sent } = setup();

		await submission.submit();

		expect(log).toEqual([
			"create",
			"bump",
			"setLast",
			"clearDraft",
			"clear",
			"close",
		]);
		expect(sent()?.attachments).toEqual([
			{ filename: "a.txt", content_base64: "aGVsbG8=" },
		]);
		expect(sent()?.links).toEqual([{ field: "relates_to", target: "LOG-9" }]);
		expect(submission.created).toEqual({ id: "LOG-1", title: "new task" });
		expect(submission.outcome.kind).toBe("done");
	});

	it("has no pending or retry state after a failure", async () => {
		const { submission, log } = setup({ createFails: true });

		await submission.submit();

		expect(submission.outcome.kind).toBe("editing");
		expect(submission.failure).toBe("creation failed");
		expect(submission.created).toBeNull();
		expect(log).toEqual(["create"]);
	});

	it("resets for another task when keepOpen is set", async () => {
		const { submission, log } = setup({ keepOpen: true });

		await submission.submit();

		expect(log).toEqual([
			"create",
			"bump",
			"setLast",
			"clearDraft",
			"clear",
			"reset",
		]);
		expect(submission.created).toBeNull();
	});
});
