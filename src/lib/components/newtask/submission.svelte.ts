import type { CreatedTask } from "#lib/state/drafts/draft.svelte.ts";
import type {
	UploadFailure,
	UploadOutcome,
} from "#lib/tasks/attachments/attachments.ts";
import type { TaskFieldValues } from "#lib/tasks/fields/fields.ts";
import {
	type taskCreatePayload,
	validateTaskDraft,
} from "#lib/tasks/fields/fields.ts";
import { failureMessage, messageOf } from "#lib/tasks/presentation/display.ts";
import {
	addConnection,
	type LinkCommands,
} from "#lib/tasks/relations/connections.ts";
import {
	applyLinkJobs,
	LINK_FIELDS,
	type LinkFailure,
	type LinkField,
	linkLabel,
	type TaskLinkDraft,
} from "#lib/tasks/relations/links.ts";

export interface SubmissionTasks extends LinkCommands {
	create(input: ReturnType<typeof taskCreatePayload>): Promise<CreatedTask>;
	bumpAttachments(id: string, count: number): void;
}

export interface SubmissionAttachments {
	readonly count: number;
	upload(taskId: string): Promise<UploadOutcome>;
}

export interface SubmissionDrafts {
	setLast(task: CreatedTask): void;
	clearDraft(): void;
}

export interface SubmissionOptions {
	tasks: SubmissionTasks;
	attachments: SubmissionAttachments;
	values: () => TaskFieldValues;
	title: () => string;
	links: () => TaskLinkDraft;
	removeLink: (field: LinkField, id: string) => void;
	payload: () => ReturnType<typeof taskCreatePayload>;
	draftStore: SubmissionDrafts;
	keepOpen: () => boolean;
	onClose: () => void;
	onOpen?: (id: string) => void;
	reset: () => void;
}

export type CreateOutcome =
	| { kind: "editing" }
	| { kind: "creating" }
	| {
			kind: "pending";
			task: CreatedTask;
			files: UploadFailure[];
			linkFailures: LinkFailure[];
			message: string;
	  }
	| { kind: "retrying"; task: CreatedTask }
	| { kind: "done"; task: CreatedTask };

export function createTaskSubmission(options: SubmissionOptions) {
	let outcome = $state<CreateOutcome>({ kind: "editing" });
	let validationFailure = $state<string | null>(null);
	let invalid = $state(false);
	let committed = $state(false);

	const created = $derived(
		outcome.kind === "pending" ||
			outcome.kind === "retrying" ||
			outcome.kind === "done"
			? outcome.task
			: null,
	);
	const saving = $derived(
		outcome.kind === "creating" || outcome.kind === "retrying",
	);
	const failure = $derived(
		validationFailure ?? (outcome.kind === "pending" ? outcome.message : null),
	);
	const retryLabel = $derived(
		outcome.kind === "pending"
			? outcome.files.length > 0
				? "Retry upload"
				: outcome.linkFailures.length > 0
					? "Retry links"
					: "Done"
			: "Done",
	);

	function clearError() {
		validationFailure = null;
		invalid = false;
	}

	function invalidField(message: string) {
		validationFailure = message;
		invalid = true;
	}

	function pending(
		task: CreatedTask,
		files: UploadFailure[],
		linkFailures: LinkFailure[],
	): CreateOutcome {
		let message = "";
		if (files.length > 0) {
			message = failureMessage(
				files.map((file) => ({ label: file.name, message: file.message })),
				"file",
				"not attached",
			);
		} else if (linkFailures.length > 0) {
			message = failureMessage(
				linkFailures.map((item) => ({
					label: linkLabel(item.field, item.target),
					message: item.message,
				})),
				"link",
				"not saved",
			);
		}
		return { kind: "pending", task, files, linkFailures, message };
	}

	async function upload(taskId: string): Promise<UploadFailure[]> {
		if (options.attachments.count === 0) return [];
		const result = await options.attachments.upload(taskId);
		if (result.attached.length > 0) {
			options.tasks.bumpAttachments(taskId, result.attached.length);
		}
		return result.failed;
	}

	async function apply(taskId: string): Promise<LinkFailure[]> {
		const jobs = LINK_FIELDS.flatMap((field) =>
			options.links()[field].map((target) => ({
				field,
				target,
				run: () => addConnection(options.tasks, { id: taskId }, field, target),
			})),
		);
		return applyLinkJobs(jobs, (job) =>
			options.removeLink(job.field, job.target),
		);
	}

	function finish(task: CreatedTask) {
		if (options.keepOpen()) {
			options.reset();
			return;
		}
		outcome = { kind: "done", task };
		options.onClose();
	}

	async function complete(task: CreatedTask) {
		const files = await upload(task.id);
		if (files.length > 0) {
			outcome = pending(task, files, []);
			return;
		}
		const linkFailures = await apply(task.id);
		if (linkFailures.length > 0) {
			outcome = pending(task, [], linkFailures);
			return;
		}
		finish(task);
	}

	async function retry() {
		const task = created;
		if (task === null) return;
		outcome = { kind: "retrying", task };
		try {
			await complete(task);
		} catch (error) {
			outcome = pending(task, [], []);
			validationFailure = messageOf(error);
		}
	}

	async function submit() {
		if (invalid || saving) return;
		clearError();
		if (outcome.kind !== "editing") {
			await retry();
			return;
		}
		if (options.values().project_id === "") {
			validationFailure = "create a project first";
			return;
		}
		const invalidMessage = validateTaskDraft({ title: options.title() });
		if (invalidMessage !== null) {
			validationFailure = invalidMessage;
			return;
		}

		committed = true;
		outcome = { kind: "creating" };
		let record: CreatedTask | null = null;
		try {
			const task = await options.tasks.create(options.payload());
			record = { id: task.id, title: task.title };
			options.draftStore.setLast(record);
			options.draftStore.clearDraft();
			await complete(record);
		} catch (error) {
			if (record === null) {
				committed = false;
				outcome = { kind: "editing" };
			} else {
				outcome = pending(record, [], []);
			}
			validationFailure = messageOf(error);
		}
	}

	function cancel() {
		committed = true;
		outcome = { kind: "editing" };
		options.draftStore.clearDraft();
		options.onClose();
	}

	function openCreated() {
		const task = created;
		if (task === null) return;
		if (options.onOpen === undefined) {
			options.onClose();
			return;
		}
		options.onOpen(task.id);
	}

	function reset() {
		outcome = { kind: "editing" };
		committed = false;
		validationFailure = null;
		invalid = false;
	}

	return {
		get outcome() {
			return outcome;
		},
		get created() {
			return created;
		},
		get saving() {
			return saving;
		},
		get failure() {
			return failure;
		},
		get retryLabel() {
			return retryLabel;
		},
		get committed() {
			return committed;
		},
		clearError,
		invalidField,
		submit,
		cancel,
		openCreated,
		reset,
	};
}

export type TaskSubmission = ReturnType<typeof createTaskSubmission>;
