<script lang="ts">
    // shortcut: a plain text area, until the code editor of ADR-0034
    let {
        label,
        value = $bindable(""),
        readonly = false,
        required = false,
        describedBy,
        oninput,
        onkeydown,
    }: {
        label: string;
        value?: string;
        readonly?: boolean;
        required?: boolean;
        describedBy?: string;
        oninput?: (value: string) => void;
        onkeydown?: (event: KeyboardEvent) => void;
    } = $props();

    const id = $props.id();
</script>

<div class="field">
    <label for={id}>{label}</label>
    <textarea
        {id}
        {readonly}
        {required}
        spellcheck="false"
        autocapitalize="off"
        autocomplete="off"
        wrap="off"
        aria-describedby={describedBy}
        bind:value
        oninput={(event) => oninput?.(event.currentTarget.value)}
        {onkeydown}
    ></textarea>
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

    textarea {
        width: 100%;
        height: clamp(14lh, 45dvh, 36lh);
        padding: var(--space-2) var(--space-3);
        border: var(--border-width) solid var(--border-control);
        border-radius: var(--radius-md);
        background: var(--surface-1);
        font-family: var(--font-code);
        font-variant-ligatures: none;
        line-height: var(--leading-code);
        tab-size: 4;
        resize: vertical;
    }

    textarea:read-only {
        background: var(--surface-2);
    }
</style>
