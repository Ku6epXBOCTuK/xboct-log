import type { EpicProgress } from "#lib/tasks/progress/epic-progress.ts";
import type { ClosedReason, Task } from "#lib/types.ts";

export interface TaskPanel {
	readonly task: Task;
	readonly epicProgress: EpicProgress | null;
	readonly saving: boolean;
	readonly failure: string | null;
	readonly repo: string | null;
	readonly historyOpen: boolean;
	readonly commentsOpen: boolean;
	openHistory(): void;
	closeHistory(): void;
	openComments(): void;
	closeComments(): void;
	reloadComments(): void;
	close(): void;
	closeTask(reason: ClosedReason): void;
	reopen(): void;
	remove(): void;
}
