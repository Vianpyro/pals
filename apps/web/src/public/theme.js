// Runs before the first paint so a chosen theme never flashes the device's (ADR-0055). A classic
// script outside the bundle, because the CSP allows no inline one. Any value but these two is ignored.
const chosen = /(?:^|;\s*)__Host-theme=(light|dark)(?:;|$)/.exec(document.cookie);
if (chosen) document.documentElement.dataset.theme = chosen[1];
