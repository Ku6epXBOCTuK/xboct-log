import { SvelteSet } from "svelte/reactivity";
import {
	createDocument,
	type Document,
	type DocumentKind,
	type DocumentStatus,
	deleteDocument,
	getDocument,
	getDocumentRevisions,
	getDocuments,
	restoreDocument,
	type TextRevision,
	updateDocument,
} from "#lib/api/plans/documents.ts";
import { type DataLayer, dataKey } from "#lib/data/data.svelte.ts";
import { versionedWrite } from "#lib/state/versioned-write.ts";
import type { ProjectFilter } from "#lib/types.ts";

const KINDS: DocumentKind[] = [
	"adr",
	"prd",
	"architecture",
	"research",
	"workflow",
	"guide",
	"spec",
];
const STATUSES: DocumentStatus[] = [
	"draft",
	"accepted",
	"superseded",
	"archived",
];

type DetailError = "load" | "write" | "stale";

function sortDocuments(documents: Document[]): Document[] {
	return [...documents].sort(
		(left, right) =>
			left.project_id.localeCompare(right.project_id) ||
			left.key.localeCompare(right.key, undefined, { numeric: true }),
	);
}

export interface DocumentPageOptions {
	data: DataLayer;
	project: () => ProjectFilter;
	initialDocumentId?: () => string | undefined;
}

export function createDocumentPage({
	data,
	project,
	initialDocumentId,
}: DocumentPageOptions) {
	const entities = data.entities<Document>("documents");
	const revisionsById = data.cell<Record<string, TextRevision[]>>(
		"revisions:documents",
		{},
	);
	const form = $state<{ title: string; kind: DocumentKind }>({
		title: "",
		kind: "adr",
	});
	const drafts = $state<Record<string, string>>({});
	let loaded = $state(false);
	let failed = $state(false);
	let appliedInitialId = $state<string | null>(null);
	let selectedId = $state<string | null>(null);
	let activeProject = $state<ProjectFilter | undefined>(undefined);
	let saving = $state(false);
	let detailError = $state<DetailError | null>(null);
	let creating = $state(false);

	const documents = $derived(
		sortDocuments(
			entities
				.all()
				.filter(
					(document) => project() === null || document.project_id === project(),
				),
		),
	);
	const detail = $derived(
		selectedId === null ? null : (entities.get(selectedId) ?? null),
	);
	const revisions = $derived(
		selectedId === null ? [] : (revisionsById.value[selectedId] ?? []),
	);
	const dirty = $derived(
		detail !== null &&
			selectedId !== null &&
			drafts[selectedId] !== undefined &&
			drafts[selectedId] !== detail.body,
	);

	async function reload(): Promise<void> {
		const current = project();
		const initial = initialDocumentId?.();
		if (activeProject !== current) {
			selectedId = null;
			appliedInitialId = null;
			activeProject = current;
		}
		try {
			await data.load(
				dataKey("documents", "list", current ?? ""),
				() => getDocuments({ project_id: current ?? undefined }),
				(items) => {
					const present = new SvelteSet(items.map((item) => item.id));
					for (const document of entities.all()) {
						if (
							(current === null || document.project_id === current) &&
							!present.has(document.id)
						) {
							entities.remove(document.id);
						}
					}
					for (const item of items) entities.put(item);
					if (
						initial !== undefined &&
						appliedInitialId !== initial &&
						items.some(
							(item) => item.id === initial && item.project_id === current,
						)
					) {
						selectedId = initial;
						appliedInitialId = initial;
					}
					failed = false;
				},
				true,
			);
		} catch {
			failed = true;
		}
		loaded = true;
	}

	async function reloadRevisions(id: string): Promise<void> {
		try {
			await data.load(
				dataKey("documents", "revisions", id),
				() => getDocumentRevisions({ document_id: id }),
				(value) => {
					revisionsById.set({ ...revisionsById.value, [id]: value });
				},
			);
		} catch {
			detailError = "load";
		}
	}

	async function loadDetail(id: string): Promise<void> {
		try {
			await data.load(
				dataKey("documents", "record", id),
				() => getDocument({ document_id: id }),
				(document) => {
					entities.put(document);
					if (selectedId === id) detailError = null;
				},
				true,
			);
			await reloadRevisions(id);
		} catch {
			detailError = "load";
		}
	}

	function clearDetail(): void {
		selectedId = null;
		detailError = null;
	}

	async function submitNew(): Promise<void> {
		const title = form.title.trim();
		const current = project();
		if (title === "" || current === null) return;
		creating = true;
		try {
			const document = await createDocument({
				project_id: current,
				kind: form.kind,
				title,
			});
			entities.put(document);
			form.title = "";
			selectedId = document.id;
			detailError = null;
		} catch {
			failed = true;
		} finally {
			creating = false;
		}
	}

	async function save(): Promise<void> {
		if (detail === null || !dirty) return;
		const current = detail;
		const body = drafts[current.id] ?? current.body;
		saving = true;
		try {
			const result = await versionedWrite(
				() =>
					updateDocument({
						document_id: current.id,
						patch: { body },
						expected_updated_at: current.updated_at,
					}),
				() => getDocument({ document_id: current.id }),
			);
			if (result.kind === "failed") {
				detailError = "write";
				return;
			}
			entities.put(result.value);
			detailError = result.kind === "stale" ? "stale" : null;
			if (result.kind === "ok") await reloadRevisions(result.value.id);
		} finally {
			saving = false;
		}
	}

	async function setStatus(status: DocumentStatus): Promise<void> {
		if (detail === null) return;
		const current = detail;
		const result = await versionedWrite(
			() =>
				updateDocument({
					document_id: current.id,
					patch: { status },
					expected_updated_at: current.updated_at,
				}),
			() => getDocument({ document_id: current.id }),
		);
		if (result.kind === "failed") {
			detailError = "write";
			return;
		}
		entities.put(result.value);
		detailError = result.kind === "stale" ? "stale" : null;
	}

	async function toggleDelete(document: Document): Promise<void> {
		try {
			if (document.deleted_at === null) {
				await deleteDocument({ document_id: document.id });
				entities.remove(document.id);
				if (selectedId === document.id) {
					selectedId = null;
					detailError = null;
				}
			} else {
				const restored = await restoreDocument({
					document_id: document.id,
				});
				entities.put(restored);
			}
			failed = false;
		} catch {
			failed = true;
		}
	}

	return {
		get documents() {
			return documents;
		},
		get kinds() {
			return KINDS;
		},
		get statuses() {
			return STATUSES;
		},
		get form() {
			return form;
		},
		get draftBody() {
			return selectedId === null
				? ""
				: (drafts[selectedId] ?? detail?.body ?? "");
		},
		set draftBody(value: string) {
			if (selectedId !== null) drafts[selectedId] = value;
		},
		get loaded() {
			return loaded;
		},
		get failed() {
			return failed;
		},
		get detailError() {
			return detailError;
		},
		get selectedId() {
			return selectedId;
		},
		get detail() {
			return detail;
		},
		get revisions() {
			return revisions;
		},
		get dirty() {
			return dirty;
		},
		get saving() {
			return saving;
		},
		get creating() {
			return creating;
		},
		select(id: string) {
			selectedId = id;
		},
		clearDetail,
		reload,
		loadDetail,
		submitNew,
		save,
		setStatus,
		toggleDelete,
	};
}

export type DocumentPage = ReturnType<typeof createDocumentPage>;
