// Stands in for @log791/ui/api in the demo's build (vite.demo.config.js)
import { server } from "./instance.ts";

export const {
    signIn,
    signOut,
    preferences,
    chooseTheme,
    capabilities,
    catalog,
    exercises,
    results,
    resultsFile,
    statement,
    visibleCases,
    history,
    draft,
    saveDraft,
    submit,
    progress,
} = server.api;
