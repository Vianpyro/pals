// Ahead of main.ts (vite.demo.config.js), so that the band comes above the page
import { chooseLanguage } from "@log791/ui/i18n";
import { mount } from "svelte";
import Banner from "./Banner.svelte";

const language = chooseLanguage(null, navigator.languages, ["en", "fr"]) === "fr" ? "fr" : "en";
mount(Banner, { target: document.body, props: { language } });
