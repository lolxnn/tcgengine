import { mount } from 'svelte';
import App from './App.svelte';
import { game } from './lib/game.svelte';
import { settings } from './lib/settings.svelte';
import { ui } from './lib/ui.svelte';
import './app.css';

const app = mount(App, { target: document.getElementById('app')! });
void game.init();
// For the console (and the browser tests): the stores driving the page.
Object.assign(window, { tcg: { game, ui, settings } });

export default app;
