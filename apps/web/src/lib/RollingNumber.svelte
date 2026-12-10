<script lang="ts">
    // Each digit rolls to its new value; assistive technology reads only the value (ADR-0055)
    // The caller's format, so the digits are written in the page's language
    let { value, format }: { value: number; format: Intl.NumberFormat } = $props();
    const text = $derived(format.format(value));

    const DIGITS = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    // Keyed from the right, so the units stay the units when the number gains a digit
    const places = $derived([...text].map((character, index) => ({ character, place: text.length - index })));
</script>

<span class="rolling">
    <span class="value">{text}</span>
    <span class="roll" aria-hidden="true">
        {#each places as { character, place } (place)}
            {#if DIGITS.includes(character)}
                <span class="digit">
                    <span class="strip" style:--digit={character}>
                        {#each DIGITS as digit (digit)}<span>{digit}</span>{/each}
                    </span>
                </span>
            {:else}
                <span>{character}</span>
            {/if}
        {/each}
    </span>
</span>

<style>
    .rolling {
        font-variant-numeric: tabular-nums;
    }

    .value {
        position: absolute;
        width: 1px;
        height: 1px;
        overflow: hidden;
        clip-path: inset(50%);
        white-space: nowrap;
    }

    .roll {
        user-select: none;
    }

    .digit {
        display: inline-block;
        height: 1lh;
        overflow: hidden;
        vertical-align: top;
    }

    .strip {
        display: flex;
        flex-direction: column;
        transform: translateY(calc(var(--digit) * -10%));
        transition: transform var(--dur-slow) var(--ease-out);
    }

    @media (prefers-reduced-motion: reduce) {
        .strip {
            transition: none;
        }
    }
</style>
