<script lang="ts">
	import {
		addComment,
		deleteComment,
		editComment,
	} from "#lib/api/tasks/comments.ts";
	import CommentForm from "#lib/components/detail/comments/CommentForm.svelte";
	import CommentList from "#lib/components/detail/comments/CommentList.svelte";
	import ErrorNote from "#lib/components/ui/ErrorNote.svelte";
	import type { CommentsStore } from "#lib/state/tasks/comments.svelte.ts";
	import { messageOf } from "#lib/tasks/presentation/display.ts";
	import type { Comment } from "#lib/types.ts";

	interface Props {
		taskId: string;
		comments: CommentsStore;
		repo?: string | null;
	}

	let { taskId, comments, repo = null }: Props = $props();

	let items = $derived(comments.items(taskId));
	let draft = $state("");
	let editingId = $state<string | null>(null);
	let failure = $state<string | null>(null);
	let busy = $state(false);

	$effect(() => {
		void comments.load(taskId).catch((error) => {
			failure = messageOf(error);
		});
	});

	async function run(work: () => Promise<void>) {
		busy = true;
		failure = null;
		try {
			await work();
			await comments.load(taskId);
		} catch (error) {
			failure = messageOf(error);
		} finally {
			busy = false;
		}
	}

	function submit() {
		const body = draft.trim();
		if (body === "") return;
		draft = "";
		void run(async () => {
			const created = await addComment({ task_id: taskId, body });
			comments.apply(created);
		});
	}

	function startEdit(comment: Comment) {
		editingId = comment.id;
	}

	function cancelEdit() {
		editingId = null;
	}

	function saveEdit(id: string, body: string) {
		if (body === "") return;
		editingId = null;
		void run(async () => {
			const updated = await editComment({ comment_id: id, body });
			comments.apply(updated);
		});
	}

	function remove(comment: Comment) {
		void run(async () => {
			const deleted = await deleteComment({ comment_id: comment.id });
			comments.remove(taskId, deleted.id);
		});
	}
</script>

<section class="comments" aria-label="Comments">
	<div class="comments-head">
		<span class="comments-title">Comments</span>
		<span class="muted">{items.length}</span>
	</div>
	<ErrorNote message={failure} />
	<CommentList
		{items}
		{repo}
		{editingId}
		{busy}
		onstartedit={startEdit}
		onsave={saveEdit}
		oncancel={cancelEdit}
		onremove={remove}
	/>
	<CommentForm bind:value={draft} {repo} {busy} onsubmit={submit} />
</section>

<style>
	.comments {
		display: flex;
		flex-direction: column;
		gap: var(--ui-space-3);
		margin-top: var(--ui-space-4);
		padding-top: var(--ui-space-4);
		border-top: 1px solid var(--ui-line);
	}

	.comments-head {
		display: flex;
		align-items: baseline;
		gap: var(--ui-space-2);
	}

	.comments-title {
		font-size: var(--ui-fs-sm);
		font-weight: 600;
	}

	.muted {
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-xs);
	}
</style>
