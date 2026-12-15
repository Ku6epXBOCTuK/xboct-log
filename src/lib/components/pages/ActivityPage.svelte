<script lang="ts">
	import type { ActivityOp } from "#lib/api/tasks/activity.ts";
	import { listActivityLog } from "#lib/api/tasks/activity.ts";
	import ActivityFilters from "#lib/components/activity/ActivityFilters.svelte";
	import ActivityTable from "#lib/components/activity/ActivityTable.svelte";
	import AppBar from "#lib/components/layout/AppBar.svelte";
	import Pager from "#lib/components/ui/Pager.svelte";
	import { useBoard } from "#lib/state/board.svelte.ts";
	import { createPagedQuery } from "#lib/state/ui/paged.svelte.ts";
	import type {
		ActivityEntity,
		ActivityLogItem,
		ActivitySource,
	} from "#lib/types.ts";
	import { ENTITIES } from "#lib/types.ts";

	const LIMIT = 50;

	const { data, projects, filters, setActiveProject, fresh, views } =
		useBoard();

	const view = views.activity;
	let ops = $state<string[]>([]);

	const paged = createPagedQuery<ActivityLogItem>(
		data,
		"activity",
		async (offset) => {
			const { source, client, actor, op, entity, from, to } = view.current;
			const result = await listActivityLog({
				source: source === "" ? undefined : (source as ActivitySource),
				client: client === "" ? undefined : client,
				actor: actor === "" ? undefined : actor,
				op: op === "" ? undefined : (op as ActivityOp),
				entity: entity === "" ? undefined : (entity as ActivityEntity),
				project_id: filters.activeProject ?? undefined,
				from: from === "" ? undefined : `${from}T00:00:00.000Z`,
				to: to === "" ? undefined : `${to}T23:59:59.999Z`,
				limit: LIMIT,
				offset,
			});
			ops = result.ops;
			return result;
		},
		LIMIT,
	);

	$effect(() => {
		void paged.load(0);
	});

	$effect(() => {
		const offs = ENTITIES.map((entity) =>
			fresh.register(entity, () => paged.load(paged.cursor)),
		);
		return () => {
			for (const off of offs) {
				off();
			}
		};
	});

	const hasFilters = $derived(
		filters.activeProject !== null ||
			view.current.source !== "" ||
			view.current.client !== "" ||
			view.current.actor !== "" ||
			view.current.op !== "" ||
			view.current.entity !== "" ||
			view.current.from !== "" ||
			view.current.to !== "",
	);
</script>

<section class="activity-page">
	<AppBar>
		{#snippet leading()}
			<h1>Activity</h1>
			<span class="muted">{paged.total} entries</span>
		{/snippet}
	</AppBar>

	<ActivityFilters
		projects={projects.all}
		activeProject={filters.activeProject}
		{ops}
		bind:source={view.current.source}
		bind:client={view.current.client}
		bind:actor={view.current.actor}
		bind:op={view.current.op}
		bind:entity={view.current.entity}
		bind:from={view.current.from}
		bind:to={view.current.to}
		onproject={setActiveProject}
	/>

	{#if paged.failed}
		<p class="empty">Activity log is unavailable</p>
	{:else if !paged.loaded}
		<p class="empty">Loading…</p>
	{:else if paged.items.length === 0}
		<p class="empty">
			{hasFilters ? "No entries match the filters" : "No activity recorded yet"}
		</p>
	{:else}
		<div class="table-wrap">
			<ActivityTable items={paged.items} showEntity />
		</div>
	{/if}

	<Pager
		offset={paged.offset}
		size={paged.size}
		pageSize={paged.pageSize}
		total={paged.total}
		emptyLabel="0 entries"
		onchange={(next) => void paged.load(next)}
	/>
</section>

<style>
	.activity-page {
		flex: 1 1 auto;
		min-width: 0;
		display: flex;
		flex-direction: column;
		height: 100%;
		background: var(--ui-bg);
	}

	.table-wrap {
		flex: 1 1 auto;
		min-height: 0;
		overflow: auto;
		padding: 0 var(--app-edge-pad);
	}

	.empty {
		margin: 0;
		padding: var(--ui-space-6) var(--app-edge-pad);
		color: var(--ui-fg-muted);
		font-size: var(--ui-fs-sm);
	}
</style>
