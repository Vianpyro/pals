<script lang="ts">
    import RowList from "./lib/RowList.svelte";

    // The exercises a student drew in an open activity, in their own order (ADR-0044)
    let { id, title, exercises, onOpen }: { id: string; title: string; exercises: string[]; onOpen: (exercise: string) => void } = $props();
</script>

<section aria-labelledby="activity-title">
    <h1 id="activity-title">{title}</h1>
    <RowList items={exercises} key={(exercise) => exercise} labelledBy="activity-title" name="activity:{id}">
        {#snippet row(exercise)}
            <button type="button" class="main" onclick={() => onOpen(exercise)}>{exercise}</button>
        {/snippet}
    </RowList>
</section>

<style>
    h1 {
        view-transition-name: activity-title;
    }
</style>
