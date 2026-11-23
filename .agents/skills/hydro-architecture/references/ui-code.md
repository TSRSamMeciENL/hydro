# UI code: Svelte 5 runes and UI tests

Applies to everything under `ui/src`. Styling rules are in `../../hydro-design/SKILL.md`.

## Svelte 5 runes only

The UI is Svelte 5 (`ui/package.json`, `svelte ^5`) written with runes. Copy the patterns already in the code:

- Local state: `let x = $state(…)` (`ui/src/lib/Settings.svelte:35`).
- Computed values: `$derived(…)` or `$derived.by(() => …)` (`Settings.svelte:36`, `ui/src/App.svelte:138`).
- Props: one `let { a, b = 1, onclose }: { … } = $props();` (`ui/src/lib/AgentIcon.svelte:13`); children report
  back through callback props (`bind:` is used only on elements; no component uses `$bindable`).
- Side effects: `$effect(() => …)`, `$effect.pre` for work that must run before the DOM updates (`App.svelte:223`).
- Reusable markup: `{#snippet name(arg)}…{/snippet}` + `{@render name(x)}` (`App.svelte:1047-1108`).
- Events are plain props (`onclick={…}`, `onclose`), not `on:click` or `createEventDispatcher`.

Never write Svelte 4 syntax: no `export let`, no `$:` statements, no stores (`writable`, `svelte/store`) for local
state, no `<slot>`. None of it exists in `ui/src`, and a component that uses runes rejects it.

### `$effect` self-loops and `untrack`

An effect re-runs when any state it reads changes, including state read by functions it calls *before their first
`await`*. If such a function also writes that state, the effect triggers itself and hangs the renderer. That happened
in `Files.svelte`: `load()` read `children` synchronously while the effect reset it (phase 2 L4).

Pattern: read only the real dependencies in the effect body, then call the work inside `untrack`:

```ts
$effect(() => {
  void spaceId;              // the dependency
  untrack(() => load());     // load() may read and write any state without subscribing the effect
});
```

Examples: `ui/src/lib/Changes.svelte:72-90`, `ui/src/App.svelte:198-202` (key the effect on a `$derived` id string
so a 5 s refresh that rebuilds the same objects does not re-run it, phase 2 L4).

## UI tests

- `cd ui && npm test` runs `node --test "tests/**/*.test.ts"` (`ui/package.json`): Node's built-in runner with
  type stripping on plain TypeScript modules. There are no component tests and no test library; Svelte files cannot
  be imported (`ERR_UNKNOWN_FILE_EXTENSION`).
- So put testable logic in a `.ts` module under `ui/src/lib` and test its exported functions first; the component
  only wires it up. Examples: `terminalSize.ts` (`tests/terminalSize.test.ts`), `panels.ts`, `tabs.ts`,
  `keyboard.ts`, `markdown.ts`.
- Tests import with the extension: `import { inUse } from "../src/lib/terminalSize.ts";`.
- Node cannot resolve the extensionless value imports Vite allows between lib modules (`import { escapeHtml } from
  "./text"` in `highlight.ts` fails with `ERR_MODULE_NOT_FOUND`). `import type` is fine (it is stripped). A module
  under test must not value-import another lib module: take the function as a parameter instead, as
  `agentsByMachine(…, agentsOf)` in `ui/src/lib/agents.ts:15-19` does (its test passes `machineAgents`).
- Use only syntax Node can strip: no `enum`, no `namespace`, no parameter properties.
- Then `npm run check` (svelte-check, 0 errors / 0 warnings) and, for UI changes, the first-load measurement in
  `build-and-test.md`.
