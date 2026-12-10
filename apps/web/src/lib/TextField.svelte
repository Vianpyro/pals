<script lang="ts">
    import type { HTMLInputAttributes } from "svelte/elements";

    // `problem`: the id of the message that explains why the value was refused, if it was
    let {
        label,
        name,
        type = "text",
        autocomplete,
        required = false,
        value = $bindable(""),
        input = $bindable(),
        problem,
    }: {
        label: string;
        name: string;
        type?: "text" | "password";
        autocomplete: HTMLInputAttributes["autocomplete"];
        required?: boolean;
        value?: string;
        input?: HTMLInputElement;
        problem?: string;
    } = $props();

    const id = $props.id();
</script>

<div class="field">
    <label for={id}>{label}</label>
    <input
        {id}
        {name}
        {type}
        {autocomplete}
        {required}
        bind:value
        bind:this={input}
        aria-invalid={problem ? "true" : undefined}
        aria-describedby={problem}
    />
</div>

<style>
    .field {
        display: flex;
        flex-direction: column;
        gap: var(--space-1);
    }

    label {
        font-weight: var(--weight-medium);
    }

    input {
        height: var(--size-control);
        padding: 0 var(--space-2);
        border: var(--border-width) solid var(--border-control);
        border-radius: var(--radius-sm);
        background: var(--surface-1);
    }

    input::placeholder {
        color: var(--text-2);
    }

    input[aria-invalid="true"] {
        border-color: var(--danger-fg);
    }
</style>
