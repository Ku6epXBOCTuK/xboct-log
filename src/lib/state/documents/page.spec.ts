import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Document } from "#lib/api/plans/documents.ts";
import { ApiError } from "#lib/api/system/client.ts";
import { createDataLayer } from "#lib/data/data.svelte.ts";

const getDocuments = vi.fn();
const getDocument = vi.fn();
const createDocument = vi.fn();
const updateDocument = vi.fn();
const deleteDocument = vi.fn();
const restoreDocument = vi.fn();
const getDocumentRevisions = vi.fn();

vi.mock("#lib/api/plans/documents.ts", () => ({
	getDocuments: (input: unknown) => getDocuments(input),
	getDocument: (input: unknown) => getDocument(input),
	createDocument: (input: unknown) => createDocument(input),
	updateDocument: (input: unknown) => updateDocument(input),
	deleteDocument: (input: unknown) => deleteDocument(input),
	restoreDocument: (input: unknown) => restoreDocument(input),
	getDocumentRevisions: (input: unknown) => getDocumentRevisions(input),
}));

const { createDocumentPage } = await import(
	"#lib/state/documents/page.svelte.ts"
);

const DATE = "2026-01-01T00:00:00.000Z";
const REMOTE = "2026-03-03T00:00:00.000Z";
const NEXT = "2026-03-04T00:00:00.000Z";

function document(id: string, extra: Partial<Document> = {}): Document {
	return {
		id,
		project_id: "spa",
		number: Number(id.split("-")[1]),
		key: id,
		kind: "adr",
		title: id,
		body: "old",
		status: "draft",
		created_at: DATE,
		updated_at: DATE,
		closed_at: null,
		deleted_at: null,
		...extra,
	};
}

function staleError(): ApiError {
	return new ApiError(409, "conflict", "the document changed", "stale_version");
}

beforeEach(() => {
	vi.clearAllMocks();
	getDocuments.mockResolvedValue([]);
	getDocument.mockResolvedValue(document("D-1"));
	updateDocument.mockResolvedValue(document("D-1"));
	getDocumentRevisions.mockResolvedValue([]);
});

async function loaded() {
	const store = createDocumentPage({
		data: createDataLayer(),
		project: () => null,
	});
	await store.reload();
	store.select("D-1");
	await store.loadDetail("D-1");
	getDocument.mockClear();
	return store;
}

describe("document page mutations", () => {
	it("a stale save rereads the document, keeps the draft and retries with the new version", async () => {
		const store = await loaded();
		store.draft.body = "mine";
		getDocument.mockResolvedValueOnce(
			document("D-1", { body: "remote", updated_at: REMOTE }),
		);
		updateDocument
			.mockRejectedValueOnce(staleError())
			.mockResolvedValueOnce(
				document("D-1", { body: "mine", updated_at: NEXT }),
			);

		await store.save();

		expect(getDocument).toHaveBeenCalledWith({ document_id: "D-1" });
		expect(store.detail?.body).toBe("remote");
		expect(store.detail?.updated_at).toBe(REMOTE);
		expect(store.draft.body).toBe("mine");
		expect(store.dirty).toBe(true);
		expect(store.detailError).toBe("stale");

		await store.save();

		expect(updateDocument).toHaveBeenLastCalledWith({
			document_id: "D-1",
			patch: { body: "mine" },
			expected_updated_at: REMOTE,
		});
		expect(store.detail?.body).toBe("mine");
		expect(store.detailError).toBeNull();
	});

	it("a conflict without the stale reason stays a write error and keeps the draft", async () => {
		const store = await loaded();
		store.draft.body = "mine";
		updateDocument.mockRejectedValueOnce(
			new ApiError(409, "conflict", "the document is locked"),
		);

		await store.save();

		expect(getDocument).not.toHaveBeenCalled();
		expect(store.draft.body).toBe("mine");
		expect(store.detailError).toBe("write");
	});

	it("a failed reread reports a write error and keeps the draft", async () => {
		const store = await loaded();
		store.draft.body = "mine";
		updateDocument.mockRejectedValueOnce(staleError());
		getDocument.mockRejectedValueOnce(new Error("offline"));

		await store.save();

		expect(store.draft.body).toBe("mine");
		expect(store.detailError).toBe("write");
	});

	it("a stale status write rereads the document and accepts a retry", async () => {
		const store = await loaded();
		getDocument.mockResolvedValueOnce(
			document("D-1", { status: "draft", updated_at: REMOTE }),
		);
		updateDocument
			.mockRejectedValueOnce(staleError())
			.mockResolvedValueOnce(
				document("D-1", { status: "accepted", updated_at: NEXT }),
			);

		await store.setStatus("accepted");

		expect(store.detail?.status).toBe("draft");
		expect(store.detailError).toBe("stale");

		await store.setStatus("accepted");

		expect(updateDocument).toHaveBeenLastCalledWith({
			document_id: "D-1",
			patch: { status: "accepted" },
			expected_updated_at: REMOTE,
		});
		expect(store.detail?.status).toBe("accepted");
		expect(store.detailError).toBeNull();
	});
});
