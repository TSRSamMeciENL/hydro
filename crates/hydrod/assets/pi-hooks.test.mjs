// node --test crates/hydrod/assets
import assert from "node:assert/strict";
import test from "node:test";

import hydroHooks, { createHydroHooks, lastAssistantText, linuxAncestors, summarize, target } from "./pi-hooks.mjs";

const HYDRO = { HYDRO_URL: "http://127.0.0.1:7420/", HYDRO_CONSOLE_ID: "c1", HYDRO_HOOK_SECRET: "s3" };

/** A fake /proc: `stats` maps a pid to its command name and parent id. */
function fakeProc(stats) {
	return {
		exists: (path) => path === "/proc/self/comm",
		read: (path) => {
			const [, pid, field] = path.match(/^\/proc\/(\d+)\/(comm|stat)$/) ?? [];
			const entry = stats[Number(pid)];
			if (!entry) throw new Error(`no such process: ${pid}`);
			return field === "comm" ? `${entry.name}\n` : `${pid} (${entry.name}) S ${entry.ppid} 1 1 0 0\n`;
		},
	};
}

/** A fake Pi: records handlers, then fires events at them. `services` answer each request for the jobs service in
 * turn (`undefined` leaves the request unanswered, as a Pi without the owner does). */
function fakePi(services = []) {
	const handlers = new Map();
	const tasks = [];
	const events = {
		emit: (name, request) => {
			tasks.push({ name, request });
			const service = services.shift();
			if (service) request.respond(service);
		},
	};
	return {
		on: (name, fn) => handlers.set(name, fn),
		fire: (name, event, ctx) => handlers.get(name)?.(event, ctx),
		handlers,
		events,
		tasks,
	};
}

function loaded(env, services = []) {
	const sent = [];
	const pi = fakePi(services);
	createHydroHooks({ env, send: (where, body) => sent.push({ where, body }) })(pi);
	return { pi, sent };
}

/** gentle-pi's jobs service, as its owner declares it: only `read` and `observe` are ever used. */
function fakeJobsService(statuses = []) {
	const observed = [];
	return {
		schema: "gentle-pi.desktop-jobs-service/v1",
		cancel: () => {
			throw new Error("cancel must never be called");
		},
		output: () => {
			throw new Error("output must never be called");
		},
		read: () => ({ jobs: statuses.map((status) => ({ id: "j1", label: "private-label", command: "private-command", output: "private-output", status })) }),
		observe: (fn) => observed.push(fn),
		/** A registry change to `next`, as the service tells its observers. */
		change: (...next) => {
			statuses.splice(0, statuses.length, ...next);
			for (const fn of observed) fn();
		},
	};
}

test("reports only for the main TUI agent of a Hydro console", () => {
	assert.deepEqual(target(HYDRO, "tui", 4321, ""), {
		url: "http://127.0.0.1:7420/api/hooks/pi",
		headers: { "content-type": "application/json", authorization: "Bearer s3", "x-hydro-console": "c1", "x-hydro-pids": "4321" },
	});
	// hydrod accepts the report only from the console's main agent: this process.
	assert.equal(target(HYDRO, "tui", 4321, "").headers["x-hydro-pids"], "4321");
	assert.equal(target({}, "tui"), null);
	assert.equal(target({ ...HYDRO, HYDRO_HOOK_SECRET: " " }, "tui"), null);
	assert.equal(target({ ...HYDRO, HYDRO_CONSOLE_ID: undefined }, "tui"), null);
	assert.equal(target({ ...HYDRO, GENTLE_PI_AGENTS_CHILD: "1" }, "tui"), null);
	for (const mode of ["rpc", "json", "print", undefined]) assert.equal(target(HYDRO, mode), null);
});

test("in a distro the report names the distro it comes from", () => {
	// WSL sets WSL_DISTRO_NAME inside a distro; hydrod looks there for the agent's processes.
	const where = target({ ...HYDRO, WSL_DISTRO_NAME: "Ubuntu-24.04" }, "tui", 900, "900:node");
	assert.equal(where.headers["x-hydro-distro"], "Ubuntu-24.04");
	// Never on this machine (no /proc), and never a name hydrod would put on a `wsl.exe` command line.
	assert.equal(target(HYDRO, "tui", 900, "").headers["x-hydro-distro"], undefined);
	for (const bad of ["-e", "a b", "a/b", "a\"b", "x".repeat(65), ""]) {
		assert.equal(target({ ...HYDRO, WSL_DISTRO_NAME: bad }, "tui", 900, "900:node").headers["x-hydro-distro"], undefined, JSON.stringify(bad));
	}
});

test("in a distro the report names this process and its Linux ancestors", () => {
	const fs = fakeProc({ 900: { name: "node", ppid: 700 }, 700: { name: "bash", ppid: 1 }, 1: { name: "systemd", ppid: 0 } });
	assert.equal(linuxAncestors(900, fs), "900:node,700:bash,1:systemd");
	// Names hydrod could not read as one word are cut, and a loop cannot run away.
	const odd = fakeProc({ 5: { name: "a)b c", ppid: 5 } });
	assert.equal(linuxAncestors(5, odd), "5:abc");
	// Windows has no /proc: the post is the one it always was.
	const windows = { exists: () => false, read: () => "" };
	assert.equal(linuxAncestors(1, windows), "");
	const linux = target(HYDRO, "tui", 900, "900:node,700:bash");
	assert.equal(linux.headers["x-hydro-linux"], "900:node,700:bash");
	assert.equal(linux.headers["x-hydro-pids"], "900");
});

test("outside a Hydro console it registers nothing", () => {
	const { pi } = loaded({});
	assert.equal(pi.handlers.size, 0);
	const child = loaded({ ...HYDRO, GENTLE_PI_AGENTS_CHILD: "1" });
	assert.equal(child.pi.handlers.size, 0);
});

test("sends the agent's events in the shape hydrod reads", () => {
	const { pi, sent } = loaded(HYDRO);
	const tui = { mode: "tui" };
	pi.fire("before_agent_start", { prompt: "fix the build" }, tui);
	pi.fire("agent_start", {}, tui);
	pi.fire("tool_execution_start", { toolName: "bash", args: { command: "npm test", content: "x".repeat(5000) } }, tui);
	pi.fire("ui_prompt_start", { kind: "confirm", title: "Apply the plan?" }, tui);
	pi.fire("ui_prompt_end", {}, tui);
	pi.fire("agent_end", { messages: [{ role: "user", content: "hi" }, { role: "assistant", content: [{ type: "text", text: "Done." }] }] }, tui);
	pi.fire("agent_settled", { aborted: false }, tui);
	pi.fire("tool_execution_start", { toolName: "read", args: {} }, { mode: "rpc" });
	assert.deepEqual(sent.map((s) => s.body), [
		{ event: "agent_start", prompt: "fix the build", mode: "tui" },
		{ event: "tool_execution_start", toolName: "bash", args: { command: "npm test" }, mode: "tui" },
		{ event: "ui_prompt_start", message: "Apply the plan?", kind: "confirm", mode: "tui" },
		{ event: "ui_prompt_end", mode: "tui" },
		{ event: "agent_settled", last_message: "Done.", mode: "tui" },
	]);
	assert.equal(sent[0].where.url, "http://127.0.0.1:7420/api/hooks/pi");
});

test("forwards the kind of a prompt, so a passive overlay is never a question", () => {
	const { pi, sent } = loaded(HYDRO);
	const tui = { mode: "tui" };
	// gentle-shell's Panel: `ctx.ui.custom` with no title, which asks the user nothing.
	pi.fire("ui_prompt_start", { type: "ui_prompt_start", reason: "ui_prompt", kind: "custom" }, tui);
	pi.fire("ui_prompt_end", { type: "ui_prompt_end", reason: "ui_prompt", kind: "custom" }, tui);
	pi.fire("ui_prompt_start", { type: "ui_prompt_start", reason: "ui_prompt", kind: "select", title: "Pick one" }, tui);
	// As it goes on the wire: `JSON.stringify` drops what the event did not name.
	assert.deepEqual(sent.map((s) => JSON.parse(JSON.stringify(s.body))), [
		{ event: "ui_prompt_start", kind: "custom", mode: "tui" },
		{ event: "ui_prompt_end", mode: "tui" },
		{ event: "ui_prompt_start", message: "Pick one", kind: "select", mode: "tui" },
	]);
});

test("names the tools running when a custom prompt opens, so a tool's question is told from the Panel", () => {
	const { pi, sent } = loaded(HYDRO);
	const tui = { mode: "tui" };
	const custom = { type: "ui_prompt_start", reason: "ui_prompt", kind: "custom" };
	pi.fire("tool_execution_start", { toolCallId: "a", toolName: "subagent_run" }, tui);
	pi.fire("tool_execution_start", { toolCallId: "b", toolName: "ask_user_question" }, tui);
	pi.fire("ui_prompt_start", custom, tui);
	pi.fire("tool_execution_end", { toolCallId: "b", toolName: "ask_user_question" }, tui);
	pi.fire("ui_prompt_start", custom, tui);
	// A new turn starts with no tool running, whatever end event was missed.
	pi.fire("agent_start", {}, tui);
	pi.fire("ui_prompt_start", custom, tui);
	const prompts = sent.map((s) => JSON.parse(JSON.stringify(s.body))).filter((b) => b.event === "ui_prompt_start");
	assert.deepEqual(prompts, [
		{ event: "ui_prompt_start", kind: "custom", tools: ["subagent_run", "ask_user_question"], mode: "tui" },
		{ event: "ui_prompt_start", kind: "custom", tools: ["subagent_run"], mode: "tui" },
		{ event: "ui_prompt_start", kind: "custom", mode: "tui" },
	]);
});

test("reports only how many background jobs run, never what they are", () => {
	const service = fakeJobsService([]);
	const { pi, sent } = loaded(HYDRO, [service]);
	const tui = { mode: "tui" };
	pi.fire("session_start", {}, tui);
	assert.equal(sent.length, 1, "the session reports itself, and nothing runs yet");
	// A registry change that leaves no job running is no change at all.
	service.change();
	assert.equal(sent.length, 1);
	service.change("running");
	assert.deepEqual(sent.at(-1).body, { event: "jobs", running: 1, mode: "tui" });
	service.change("running", "done", "running");
	assert.deepEqual(sent.at(-1).body, { event: "jobs", running: 2, mode: "tui" });
	// Only the count goes out: never a job's command, label, path, id or output.
	assert.equal(JSON.stringify(sent.map((s) => s.body)).includes("private-"), false);
	service.change("done");
	assert.deepEqual(sent.at(-1).body, { event: "jobs", running: 0, mode: "tui" });
	// The turn still settles, and the job subscription is kept for the next job.
	pi.fire("agent_settled", { aborted: false }, tui);
	assert.equal(sent.at(-1).body.event, "agent_settled");
	service.change("running");
	assert.deepEqual(sent.at(-1).body, { event: "jobs", running: 1, mode: "tui" });
});

test("finds the jobs service late, and ignores one that is not it", () => {
	const impostor = { schema: "someone-elses/v1", read: () => ({ jobs: [] }), observe: () => {} };
	const incomplete = { schema: "gentle-pi.desktop-jobs-service/v1", read: () => ({ jobs: [] }) };
	const service = fakeJobsService([]);
	const { pi, sent } = loaded(HYDRO, [impostor, incomplete, service]);
	const tui = { mode: "tui" };
	pi.fire("session_start", {}, tui);
	pi.fire("agent_start", {}, tui);
	// The owner loads after this hook: asked again on every settle until it answers.
	pi.fire("agent_settled", {}, tui);
	pi.fire("agent_settled", {}, tui);
	assert.equal(pi.tasks.length, 3);
	service.change("running");
	assert.deepEqual(sent.at(-1).body, { event: "jobs", running: 1, mode: "tui" });
	assert.equal(sent.filter((s) => s.body.event === "jobs").length, 1);
	// Found once: no more asking.
	pi.fire("agent_settled", {}, tui);
	assert.equal(pi.tasks.length, 3);
});

test("reports a job that is already running when the registry is found", () => {
	const service = fakeJobsService(["running"]);
	const { pi, sent } = loaded(HYDRO, [service]);
	pi.fire("session_start", {}, { mode: "tui" });
	assert.deepEqual(sent.at(-1).body, { event: "jobs", running: 1, mode: "tui" });
	assert.equal(JSON.stringify(sent.map((s) => s.body)).includes("private-"), false);
});

test("a missing or failing jobs owner changes none of the other events", () => {
	for (const events of [undefined, { emit: () => { throw new Error("no owner"); } }]) {
		const sent = [];
		const pi = { ...fakePi(), events };
		createHydroHooks({ env: HYDRO, send: (where, body) => sent.push({ where, body }) })(pi);
		const tui = { mode: "tui" };
		assert.doesNotThrow(() => pi.fire("session_start", {}, tui));
		assert.doesNotThrow(() => pi.fire("agent_start", {}, tui));
		assert.doesNotThrow(() => pi.fire("agent_settled", { aborted: false }, tui));
		assert.deepEqual(sent.map((s) => s.body.event), ["session_start", "agent_start", "agent_settled"]);
	}
});

test("reports the main TUI session as soon as it starts", () => {
	const { pi, sent } = loaded(HYDRO);
	pi.fire("session_start", { type: "session_start", reason: "startup" }, { mode: "tui" });
	pi.fire("session_start", { type: "session_start", reason: "startup" }, { mode: "rpc" });
	assert.deepEqual(sent.map((s) => s.body), [{ event: "session_start", mode: "tui" }]);
	assert.equal(sent[0].where.headers["x-hydro-pids"], String(process.pid));
});

test("a failing sender or odd events never throw", () => {
	const pi = fakePi();
	createHydroHooks({ env: HYDRO, send: () => { throw new Error("down"); } })(pi);
	assert.doesNotThrow(() => pi.fire("agent_start", undefined, { mode: "tui" }));
	assert.doesNotThrow(() => pi.fire("tool_execution_start", null, undefined));
	assert.doesNotThrow(() => hydroHooks(null));
});

test("summaries are short", () => {
	assert.deepEqual(summarize({ path: "a".repeat(3000), cmd: ["git", "status", 1] }), { cmd: "git status", path: "a".repeat(1024) });
	assert.equal(summarize(null), undefined);
	assert.equal(lastAssistantText([{ role: "assistant", content: "  " }]), undefined);
	assert.equal(lastAssistantText([{ role: "assistant", content: "ok" }, { role: "user", content: "x" }]), "ok");
});
