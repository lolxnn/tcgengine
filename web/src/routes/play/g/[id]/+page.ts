// A game's id is only known in the browser that saved it: not prerendered. No `load`: the page
// reads its id from the route (docs/architectures/web.md §3).
export const prerender = false;
