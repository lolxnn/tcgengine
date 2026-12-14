// A game's id is only known in the browser that saved it: not prerendered. No `load`: the page
// reads its id from the route (arch: web.routes).
export const prerender = false;
