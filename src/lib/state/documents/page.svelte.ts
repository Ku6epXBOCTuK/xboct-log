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
	const draft = $state({ body: "" });
	let loaded = $state(false);
	let failed = $state(false);
	let appliedInitialId = $state<string | null>(null);
	let selectedId = $state<string | null>(null);
	let draftId = $state<string | null>(null);
	let activeProject = $state<ProjectFilter | undefined>(undefined);
	let saving = $state(false);
	let failedDetail = $state(false);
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
	const dirty = $derived(detail !== null && draft.body !== detail.body);

	async function reload(): Promise<void> {
		const current = project();
		const initial = initialDocumentId?.();
		if (activeProject !== current) {
			selectedId = null;
			draftId = null;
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
			failedDetail = true;
		}
	}

	async function loadDetail(id: string): Promise<void> {
		try {
			await data.load(
				dataKey("documents", "record", id),
				() => getDocument({ document_id: id }),
				(document) => {
					entities.put(document);
					if (selectedId === id && draftId !== id) {
						draft.body = document.body;
						draftId = id;
					}
					if (selectedId === id) failedDetail = false;
				},
				true,
			);
			await reloadRevisions(id);
		} catch {
			failedDetail = true;
		}
	}

	function clearDetail(): void {
		selectedId = null;
		draftId = null;
		failedDetail = false;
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
			failedDetail = false;
		} catch {
			failed = true;
		} finally {
			creating = false;
		}
	}

	async function save(): Promise<void> {
		if (detail === null || !dirty) return;
		saving = true;
		try {
			const updated = await updateDocument({
				document_id: detail.id,
				patch: { body: draft.body },
				expected_updated_at: detail.updated_at,
			});
			entities.put(updated);
			failedDetail = false;
			await reloadRevisions(updated.id);
		} catch {
			failedDetail = true;
		} finally {
			saving = false;
		}
	}

	async function setStatus(status: DocumentStatus): Promise<void> {
		if (detail === null) return;
		try {
			const updated = await updateDocument({
				document_id: detail.id,
				patch: { status },
				expected_updated_at: detail.updated_at,
			});
			entities.put(updated);
			failedDetail = false;
		} catch {
			failedDetail = true;
		}
	}

	async function toggleDelete(document: Document): Promise<void> {
		try {
			if (document.deleted_at === null) {
				await deleteDocument({ document_id: document.id });
				entities.remove(document.id);
				if (selectedId === document.id) {
					selectedId = null;
					draftId = null;
					failedDetail = false;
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
		get draft() {
			return draft;
		},
		get loaded() {
			return loaded;
		},
		get failed() {
			return failed;
		},
		get failedDetail() {
			return failedDetail;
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
