<script lang="ts">
    import CodeBlock from "./CodeBlock.svelte";
    import Formula from "./Formula.svelte";
    import { parseMarkdown, type Block, type Inline } from "./markdown.ts";
    import { scrollable } from "./scrollable.ts";

    // Elements built from nodes, never HTML, because the source is untrusted course content (ADR-0023)
    let { source }: { source: string } = $props();

    const blocks = $derived(parseMarkdown(source));
</script>

{#snippet text(content: Inline[])}
    {#each content as node}
        {#if node.kind === "text"}{node.text}
        {:else if node.kind === "code"}<code>{node.text}</code>
        {:else if node.kind === "strong"}<strong>{@render text(node.content)}</strong>
        {:else if node.kind === "em"}<em>{@render text(node.content)}</em>
        {:else}<Formula formula={node.formula} />{/if}
    {/each}
{/snippet}

{#snippet items(list: Block[][])}
    {#each list as item}
        <li>{@render flow(item)}</li>
    {/each}
{/snippet}

{#snippet flow(list: Block[])}
    {#each list as block}
        {#if block.kind === "paragraph"}
            <p>{@render text(block.content)}</p>
        {:else if block.kind === "heading"}
            <svelte:element this={`h${block.level}`} class="heading">{@render text(block.content)}</svelte:element>
        {:else if block.kind === "code"}
            <CodeBlock text={block.text} language={block.language} />
        {:else if block.kind === "bullets"}
            <ul>{@render items(block.items)}</ul>
        {:else if block.kind === "numbers"}
            <ol start={block.start}>{@render items(block.items)}</ol>
        {:else}
            <div class="table" {@attach scrollable(source)}>
                <table>
                    <thead>
                        <tr>
                            {#each block.head as cell}
                                <th scope="col">{@render text(cell)}</th>
                            {/each}
                        </tr>
                    </thead>
                    <tbody>
                        {#each block.rows as row}
                            <tr>
                                {#each row as cell}
                                    <td>{@render text(cell)}</td>
                                {/each}
                            </tr>
                        {/each}
                    </tbody>
                </table>
            </div>
        {/if}
    {/each}
{/snippet}

<div class="markdown">{@render flow(blocks)}</div>

<style>
    .markdown {
        /* A listing is read whole, with the text around it */
        --code-height: none;

        font-size: var(--text-statement);
        line-height: var(--leading-statement);
        overflow-wrap: break-word;
    }

    p,
    ul,
    ol,
    .heading {
        margin: 0;
    }

    .markdown > :global(* + *) {
        margin-top: var(--space-3);
    }

    .markdown > :global(* + .heading) {
        margin-top: var(--space-6);
    }

    .heading {
        font-size: var(--text-title-sm);
        font-weight: var(--weight-semibold);
        line-height: var(--leading-title);
    }

    h3.heading {
        font-weight: var(--weight-medium);
    }

    strong {
        font-weight: var(--weight-semibold);
    }

    ul,
    ol {
        padding-inline-start: var(--space-6);
    }

    li::marker {
        color: var(--text-2);
        font-variant-numeric: tabular-nums;
    }

    li + li {
        margin-top: var(--space-1);
    }

    li > :global(* + *) {
        margin-top: var(--space-2);
    }

    code {
        padding: var(--space-half) var(--space-1);
        border-radius: var(--radius-xs);
        background: var(--surface-3);
        font-size: var(--text-ui);
        -webkit-box-decoration-break: clone;
        box-decoration-break: clone;
    }

    .table {
        width: fit-content;
        max-width: 100%;
        overflow-x: auto;
        border: var(--border-width) solid var(--border);
        border-radius: var(--radius-md);
        background: var(--surface-1);
        font-size: var(--text-ui);
        line-height: var(--leading-ui);
    }

    /* Inside, because the statement's own scrolling box would cut it */
    .table:focus-visible {
        outline-offset: calc(-1 * var(--focus-width));
    }

    table {
        border-spacing: 0;
    }

    th,
    td {
        height: var(--size-row);
        padding: var(--space-1) var(--space-2);
        text-align: start;
    }

    th {
        border-bottom: var(--border-width) solid var(--border);
        background: var(--surface-2);
        color: var(--text-2);
        font-weight: var(--weight-medium);
    }

    tbody tr:not(:last-child) > td {
        border-bottom: var(--border-width) solid var(--border);
    }

    /* A call split across lines is hard to read, so the table scrolls instead */
    td code {
        white-space: nowrap;
    }
</style>
