import { createContext } from "svelte";

export interface CommentRow {
	readonly busy: boolean;
	isEditing(id: string): boolean;
	startEdit(id: string): void;
	save(id: string, body: string): void;
	cancel(): void;
	remove(id: string): void;
}

export const [useCommentRow, provideCommentRow] = createContext<CommentRow>();
