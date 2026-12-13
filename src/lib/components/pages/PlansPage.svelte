<script lang="ts">
	import Button from "@ku6epxboctuk/ui-kit/components/Button.svelte";
	import Notice from "@ku6epxboctuk/ui-kit/components/Notice.svelte";
	import { onMount } from "svelte";
	import AppBar from "#lib/components/layout/AppBar.svelte";
	import PlanDetail from "#lib/components/plans/detail/PlanDetail.svelte";
	import PlanCreateForm from "#lib/components/plans/list/PlanCreateForm.svelte";
	import PlanList from "#lib/components/plans/list/PlanList.svelte";
	import PlanOpenForm from "#lib/components/plans/list/PlanOpenForm.svelte";
	import ErrorNote from "#lib/components/ui/ErrorNote.svelte";
	import { useBoard } from "#lib/state/board.svelte.ts";
	import { createPlanStore } from "#lib/state/plans/plans.svelte.ts";

	const { data, fresh, views } = useBoard();
	const store = createPlanStore(data, views.plans, () => {
		void fresh.invalidate(["plans"]);
	});

	const hidden = $derived(store.hiddenPlan);

	$effect(() => {
		if (hidden === null) return;
		const timer = setTimeout(() => store.dismissHiddenPlan(), 5000);
		return () => clearTimeout(timer);
	});

	onMount(() => {
		void store.reloadPlans(store.statusFilter, store.query);
	});

	$effect(() => {
		const offPlans = fresh.register("plans", async () => {
			await store.reloadPlans(store.statusFilter, store.query);
			if (store.showDeleted) await store.reloadDeletedPlans();
		});
		const reloadDetail = () => {
			const id = store.activeId;
			if (id !== null) return store.loadDetail(id);
		};
		const offTasks = fresh.register("tasks", reloadDetail);
		const offDocuments = fresh.register("documents", reloadDetail);
		return () => {
			offPlans();
			offTasks();
			offDocuments();
		};
	});

	$effect(() => {
		const id = store.activeId;
		if (id === null) {
			store.clearDetail();
			return;
		}
		void store.loadDetail(id);
	});
</script>

<section class="plans-page">
	<AppBar>
		{#snippet leading()}
			<h1>Plans</h1>
			<PlanCreateForm
				count={store.plans.length}
				creating={store.creating}
				failed={store.createFailed}
				oncreate={(name, status) => store.create(name, status)}
			/>
			<PlanOpenForm failed={store.openFailed} onopen={(id) => store.open(id)} />
		{/snippet}
	</AppBar>

	{#if hidden !== null}
		<div
			class="notice-wrap"
			data-state="hidden-plan"
			data-testid="hidden-plan-notice"
		>
			<Notice tone="info" variant="box" size="sm" role="status">
				Plan {hidden.planName} is in
				{hidden.group === "closed" ? "Closed" : "Active"}
				plans.
				<Button
					variant="secondary"
					size="sm"
					onclick={() => void store.setStatusFilter(hidden.group)}
				>
					Show {hidden.group === "closed" ? "closed" : "active"} plans
				</Button>
			</Notice>
		</div>
	{/if}

	{#if store.failed}
		<div class="error-wrap">
			<ErrorNote message="Plans are unavailable" />
		</div>
	{/if}

	{#if !store.loaded}
		<p class="empty">Loading…</p>
	{:else}
		<div class="columns" class:deleted-mode={store.showDeleted}>
			<PlanList {store} />
			{#if !store.showDeleted}
				<div class="detail">
					<PlanDetail {store} />
				</div>
			{/if}
		</div>
	{/if}
</section>

<style>
	.plans-page {
		flex: 1 1 auto;
		min-width: 0;
		display: flex;
		flex-direction: column;
		height: 100%;
		background: var(--ui-panel);
	}

	.notice-wrap {
		margin: 0 var(--ui-space-4) var(--ui-space-3);
	}

	.error-wrap {
		margin: 0 var(--ui-space-4) var(--ui-space-3);
	}

	.empty {
		margin: 0;
		padding: var(--ui-space-8) var(--ui-space-4);
		color: var(--ui-fg-secondary);
		font-size: var(--ui-fs-sm);
	}

	.columns {
		flex: 1 1 auto;
		min-height: 0;
		display: grid;
		grid-template-columns: calc(var(--ui-space-4) * 20) minmax(0, 1fr);
	}

	.columns.deleted-mode {
		grid-template-columns: minmax(0, 1fr);
	}

	.detail {
		min-width: 0;
		overflow: auto;
		padding: var(--ui-space-4) var(--ui-space-5);
	}
</style>
