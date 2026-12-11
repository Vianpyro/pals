<script lang="ts">
    import type { ExerciseEntry } from "@log791/contracts/ExerciseEntry";
    import RowList from "./lib/RowList.svelte";

    // The exercises a student drew in an open activity, in their own order (ADR-0044)
    let {
        id,
        title,
        exercises,
        onOpen,
    }: { id: string; title: string; exercises: ExerciseEntry[]; onOpen: (exercise: ExerciseEntry) => void } = $props();
</script>

<section aria-labelledby="activity-title">
    <h1 id="activity-title">{title}</h1>
    <RowList items={exercises} key={(exercise) => exercise.id} labelledBy="activity-title" name="activity:{id}">
        {#snippet row(exercise)}
            <button type="button" class="main" onclick={() => onOpen(exercise)}>{exercise.title}</button>
        {/snippet}
    </RowList>
</section>

