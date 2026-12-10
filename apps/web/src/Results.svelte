<script lang="ts">
    import type { StudentGrade } from "@log791/contracts/StudentGrade";
    import { resultsFile } from "@log791/ui/api";
    import type { Translate } from "./lib/i18n.ts";
    import { gradeText } from "./lib/messages.ts";

    let {
        t,
        space,
        activity,
        title,
        grades,
    }: { t: Translate; space: string; activity: string; title: string; grades: StudentGrade[] } = $props();
</script>

<section aria-labelledby="results-title">
    <h3 id="results-title">{t("results.title", { title })}</h3>
    <p><a href={resultsFile(space, activity)} download>{t("results.download")}</a></p>

    {#if grades.length === 0}
        <p>{t("results.empty")}</p>
    {:else}
        <table aria-labelledby="results-title">
            <thead>
                <tr>
                    <th scope="col">{t("results.account")}</th>
                    <th scope="col">{t("results.group")}</th>
                    <th scope="col">{t("results.grade")}</th>
                </tr>
            </thead>
            <tbody>
                {#each grades as row (row.account)}
                    <tr>
                        <th scope="row">{row.account}</th>
                        <td>{row.group ?? t("results.noGroup")}</td>
                        <td>{gradeText(t, row)}</td>
                    </tr>
                {/each}
            </tbody>
        </table>
    {/if}
</section>
