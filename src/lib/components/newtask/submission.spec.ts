import { describe, expect, it, vi } from "vitest";
import type { UploadOutcome } from "#lib/tasks/attachments/attachments.ts";
import {
	blankTaskDraft,
	type TaskFieldValues,
	taskCreatePayload,
} from "#lib/tasks/fields/fields.ts";
import {
	emptyLinkDraft,
	type LinkField,
	type TaskLinkDraft,
} from "#lib/tasks/relations/links.ts";
import type { Task } from "#lib/types.ts";
import {
	createTaskSubmission,
	type SubmissionOptions,
	type SubmissionTasks,
} from "./submission.svelte.ts";

function task(id: string): Task {
	return {
		attachments_count: 0,
		blocked_by: [],
		blocks: [],
		relates_to: [],
		duplicates: [],
		duplicated_by: [],
		plan_ids: [],
		id,
		project_id: "SPA",
		number: 1,
		title: id,
		description: "",
		status: "backlog",
		priority: "medium",
		is_epic: false,
		epic_id: null,
		scope_id: null,
		estimate: null,
		assignee: null,
		due_at: null,
		tags: [],
		created_at: "2026-01-01T00:00:00.000Z",
		updated_at: "2026-01-01T00:00:00.000Z",
		closed_at: null,
		closed_reason: null,
		blocked_reason: null,
		deleted_at: null,
	};
}

function setup(
	uploads: UploadOutcome[],
	extra: {
		linkFails?: boolean;
		keepOpen?: boolean;
		createFails?: boolean;
	} = {},
) {
	const log: string[] = [];
	const values: TaskFieldValues = blankTaskDraft(
		{ epicId: null, scopeId: null },
		[],
	);
	values.project_id = "SPA";
	const links: TaskLinkDraft = {
		...emptyLinkDraft(),
		relates_to: ["LOG-9"],
	};
	let uploadIndex = 0;
	const tasks: SubmissionTasks = {
		create: vi.fn(async () => {
			log.push("create");
			if (extra.createFails) throw new Error("creation failed");
			return { id: "LOG-1", title: "new task" };
		}),
		bumpAttachments: vi.fn(() => log.push("bump")),
		addBlocker: vi.fn(async () => {
			log.push("blocker");
			return task("LOG-9");
		}),
		removeBlocker: vi.fn(async () => task("LOG-9")),
		addLink: vi.fn(async () => {
			log.push("link");
			if (extra.linkFails) throw new Error("link refused");
			return task("LOG-9");
		}),
		removeLink: vi.fn(async () => task("LOG-9")),
	};
	const options: SubmissionOptions = {
		tasks,
		attachments: {
			get count() {
				return uploads.length - uploadIndex;
			},
			upload: async () => {
				log.push("upload");
				return uploads[uploadIndex++] ?? { attached: [], failed: [] };
			},
		},
		values: () => values,
		title: () => "new task",
		links: () => links,
		removeLink: (field: LinkField, id: string) => {
			links[field] = links[field].filter((item) => item !== id);
		},
		payload: () => taskCreatePayload(values, "new task"),
		draftStore: {
			setLast: vi.fn(),
			clearDraft: vi.fn(),
		},
		keepOpen: () => extra.keepOpen ?? false,
		onClose: () => log.push("close"),
		onOpen: vi.fn(),
		reset: () => log.push("reset"),
	};
	return { submission: createTaskSubmission(options), links, log, tasks };
}

describe("task submission", () => {
	it("does not apply links while an attachment is still failing", async () => {
		const { submission, log } = setup([
			{ attached: [], failed: [{ name: "a.txt", message: "offline" }] },
		]);

		await submission.submit();

		expect(log).toEqual(["create", "upload"]);
		expect(submission.outcome.kind).toBe("pending");
		expect(submission.failure).toBe("1 file was not attached: a.txt: offline");
		expect(submission.retryLabel).toBe("Retry upload");
	});

	it("uploads the remaining files and then applies links on retry", async () => {
		const { submission, log } = setup([
			{ attached: [], failed: [{ name: "a.txt", message: "offline" }] },
			{ attached: ["file-1"], failed: [] },
		]);

		await submission.submit();
		await submission.submit();

		expect(log).toEqual([
			"create",
			"upload",
			"upload",
			"bump",
			"link",
			"close",
		]);
		expect(submission.created).toEqual({ id: "LOG-1", title: "new task" });
		expect(submission.outcome.kind).toBe("done");
	});

	it("keeps a failed link in the draft and reports it", async () => {
		const { submission, links } = setup(
			[{ attached: ["file-1"], failed: [] }],
			{
				linkFails: true,
			},
		);

		await submission.submit();

		expect(links.relates_to).toEqual(["LOG-9"]);
		expect(submission.failure).toBe(
			"1 link was not saved: relates to LOG-9: link refused",
		);
		expect(submission.retryLabel).toBe("Retry links");
	});

	it("returns to editing when the task itself was not created", async () => {
		const { submission } = setup([], { createFails: true });

		await submission.submit();

		expect(submission.created).toBeNull();
		expect(submission.saving).toBe(false);
		expect(submission.outcome.kind).toBe("editing");
		expect(submission.failure).toBe("creation failed");
	});

	it("resets for another task or closes after full success", async () => {
		const keep = setup([{ attached: ["file-1"], failed: [] }], {
			keepOpen: true,
		});
		await keep.submission.submit();
		expect(keep.log).toEqual(["create", "upload", "bump", "link", "reset"]);
		expect(keep.submission.created).toBeNull();

		const close = setup([{ attached: ["file-1"], failed: [] }]);
		await close.submission.submit();
		expect(close.log).toEqual(["create", "upload", "bump", "link", "close"]);
	});
});
