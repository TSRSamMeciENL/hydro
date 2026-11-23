# Changing a wire type end to end

A phone keeps talking to every paired machine, and those machines may run an older hydrod; a desktop or browser may
also be older than its daemon. Every contract change must work in both directions. Follow these steps in order.

1. **Proto first** (`crates/hydro-proto/src/lib.rs`). Add the field as optional for old peers:
   - Something hydrod receives from clients: `#[serde(default)]`, so older clients that omit it still parse.
     Example: `ClientMsg::Resize { in_use: Option<bool> }` with `#[serde(default, skip_serializing_if =
     "Option::is_none")]` (`:171-177`). Absent means the old behaviour: only a client's first size applies.
   - Something hydrod sends: `Option<T>` + `skip_serializing_if = "Option::is_none"` when "unknown" differs from a
     value. Example: `AgentInfo::hooks: Option<HookHealth>` (`:82-84`), repeated in `DaemonEvent::Agent` (`:130-132`).
   - Never rename or remove a field or an enum value that clients already read. Keep `rename_all` casing.
   - Pin the old shape in a proto unit test: `agent_info_without_activity_or_source_is_a_terminal_guess`
     (`:630`) parses JSON from before the field existed.
2. **Daemon**: set the field in `crates/hydrod`, and test it through the HTTP/WS API (`hydro-daemon` skill). Test
   both shapes: `tests/consoles.rs` `resize` (`:378`, old client, no `in_use`) and `resize_in_use` (`:383`), used by
   `a_watching_clients_resize_does_not_take_over_the_console_size` (`:429`) and the tests after it.
3. **UI type** (`ui/src/lib/api.ts`): mirror it as an optional field and say what absence means, for example
   `hooks?: "reporting" | "silent"` "absent from older daemons (unknown)" (`api.ts:45-46`). Messages the UI only
   sends may stay inline at the send site (`ui/src/lib/Terminal.svelte:126-127`).
4. **UI code paths against an older daemon**: treat a missing field as unknown, never as false or zero. Hide what
   depends on it: `App.svelte:404-407` loads the hook texts only once some agent reports `hooks`. A new route
   answers an old daemon with 404 `not found` (unknown `/api/*`, `api.rs:107`); map it to an "unknown" state, not an
   error (`ui/src/lib/pairingNetwork.ts:54-56`). Machine probes treat any non-OK status as offline
   (`ui/src/lib/probe.ts:9-10`), so a probe must only call routes every paired version has.
5. **UI tests** (plain TS, see `ui-code.md`): cover the new field and the older daemon, for example
   `ui/tests/hooks.test.ts:25`, `ui/tests/events.test.ts:183`, `ui/tests/pairingNetwork.test.ts:55`.
6. **Docs**: update `api-contract.md` (route table or message shape) in the same change.
7. Verify: `cargo test --workspace`, `cd ui && npm test`, `npm run check`, and the first-load measurement when the UI
   grew (`build-and-test.md`).
