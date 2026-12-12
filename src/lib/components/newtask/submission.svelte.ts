import type { CreatedTask } from "#lib/state/drafts/draft.svelte.ts";
import { fileToBase64 } from "#lib/tasks/attachments/attachments.ts";
import {
	taskCreatePayload,
	type TaskFieldValues,
	validateTaskDraft,
} from "#lib/tasks/fields/fields.ts";
import { messageOf } from "#lib/tasks/presentation/display.ts";
import {
	LINK_FIELDS,
	type LinkField,
	type TaskLinkDraft,
} from "#lib/tasks/relations/links.ts";

export interface SubmissionTasks {
	create(input: ReturnType<typeof taskCreatePayload>): Promise<CreatedReply>;
	bumpAttachments(id: string, count: number): void;
}

export interface CreatedReply {
	id: string;
	title: string;
	attachments: unknown[];
}

export interface SubmissionAttachments {
	readonly files: File[];
	clear(): void;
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
	draftStore: SubmissionDrafts;
	keepOpen: () => boolean;
	onClose: () => void;
	onOpen?: (id: string) => void;
	reset: () => void;
}

export type CreateOutcome =
	| { kind: "editing" }
	| { kind: "creating" }
	| { kind: "done"; task: CreatedTask };

export function createTaskSubmission(options: SubmissionOptions) {
	let outcome = $state<CreateOutcome>({ kind: "editing" });
	let validationFailure = $state<string | null>(null);
	let invalid = $state(false);
	let committed = $state(false);

	const created = $derived(outcome.kind === "done" ? outcome.task : null);
	const saving = $derived(outcome.kind === "creating");
	const failure = $derived(validationFailure);

	function clearError() {
		validationFailure = null;
		invalid = false;
	}

	function invalidField(message: string) {
		validationFailure = message;
		invalid = true;
	}

	function finish(task: CreatedTask) {
		if (options.keepOpen()) {
			options.reset();
			return;
		}
		outcome = { kind: "done", task };
		options.onClose();
	}

	async function submit() {
		if (invalid || saving) return;
		clearError();
		if (outcome.kind !== "editing") return;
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
		try {
			const attachments = await Promise.all(
				options.attachments.files.map(async (file) => ({
					filename: file.name,
					content_base64: await fileToBase64(file),
				})),
			);
			const links = LINK_FIELDS.flatMap((field: LinkField) =>
				options.links()[field].map((target) => ({ field, target })),
			);
			const task = await options.tasks.create(
				taskCreatePayload(options.values(), options.title(), {
					attachments,
					links,
				}),
			);
			options.tasks.bumpAttachments(task.id, task.attachments.length);
			const record = { id: task.id, title: task.title };
			options.draftStore.setLast(record);
			options.draftStore.clearDraft();
			options.attachments.clear();
			finish(record);
		} catch (error) {
			committed = false;
			outcome = { kind: "editing" };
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
