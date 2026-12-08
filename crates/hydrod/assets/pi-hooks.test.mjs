// node --test crates/hydrod/assets
import assert from "node:assert/strict";
import test from "node:test";

import hydroHooks, { createHydroHooks, helperList, lastAssistantText, linuxAncestors, pollHelpers, summarize, target } from "./pi-hooks.mjs";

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

/** A fake Pi: records handlers, then fires events at them. `services` answer each request on a channel in turn
 * (`undefined` leaves the request unanswered, as a Pi without that owner does). `bus` fires a gentle-shell event bus
 * channel, and `subscribers` is how many handlers a channel still has. */
function fakePi(services = {}) {
	const handlers = new Map();
	const tasks = [];
	const channels = new Map();
	const events = {
		emit: (name, request) => {
			tasks.push({ name, request });
			const service = (services[name] ?? []).shift();
			if (service) request.respond(service);
		},
		on: (name, fn) => {
			channels.set(name, [...(channels.get(name) ?? []), fn]);
			return () => channels.set(name, (channels.get(name) ?? []).filter((f) => f !== fn));
		},
	};
	return {
		on: (name, fn) => handlers.set(name, fn),
		fire: (name, event, ctx) => handlers.get(name)?.(event, ctx),
		bus: (name, event) => {
			for (const fn of [...(channels.get(name) ?? [])]) fn(event);
		},
		subscribers: (name) => (channels.get(name) ?? []).length,
		handlers,
		events,
		tasks,
	};
}

/** A fake helper poll: `answers` (one per request, by call number) is what hydrod says, and asking past the last one
 * ends the poll, the way a daemon that stopped holding the request would. */
function fakeRequest(answers = []) {
	const calls = [];
	const fn = async (url, headers, body, signal) => {
		calls.push({ url, headers, body, signal });
		const answer = answers[calls.length - 1];
		if (answer === undefined) throw new Error("no more answers");
		return answer;
	};
	fn.calls = calls;
	return fn;
}

function loaded(env, services = {}, request = fakeRequest()) {
	const sent = [];
	const pi = fakePi(services);
	createHydroHooks({ env, send: (where, body) => sent.push({ where, body }), request, pause: async () => {} })(pi);
	return { pi, sent, request };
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

/** gentle-pi's agents service, as its owner declares it. */
function fakeAgentsService(agents = []) {
	const cancelled = [];
	return {
		schema: "gentle-pi.desktop-agents-service/v1",
		read: () => ({ agents }),
		cancel: (id) => {
			cancelled.push(id);
			return { kind: "not_found" };
		},
		observe: () => () => {},
		dispose: () => {},
		cancelled,
	};
}

test("lists the subagents and jobs of the session, never what they run", () => {
	const agents = fakeAgentsService([
		{ id: "t1", agent: "reviewer", status: "running", model: "m", lastStep: "running", usage: { total: 0, cost: 0 }, prompt: "private-prompt", cwd: "private-path" },
	]);
	// A job the registry gave no label of its own: it falls back to its command, which is never shown.
	const jobs = {
		schema: "gentle-pi.desktop-jobs-service/v1",
		read: () => ({ jobs: [{ id: "j1", label: "Background job", command: "private-command", output: "private-output", status: "running" }] }),
		cancel: () => {
			throw new Error("cancel must never be called");
		},
		observe: () => {},
	};
	const { pi, request } = loaded(HYDRO, { "gentle:desktop:jobs-service": [jobs], "gentle:desktop:agents-service": [agents] });
	pi.fire("session_start", {}, { mode: "tui" });
	assert.equal(request.calls.length, 1, "the session's first poll reports its helpers");
	const body = request.calls[0].body;
	assert.equal(request.calls[0].url, "http://127.0.0.1:7420/api/hooks/pi/helpers");
	assert.deepEqual(body.helpers, [
		{ kind: "subagent", id: "t1", status: "running", label: "reviewer", agent: "reviewer" },
		{ kind: "job", id: "j1", status: "running", label: "Job en segundo plano" },
	]);
	assert.equal(JSON.stringify(body).includes("private-"), false, "never a prompt, path, command or output");
});

test("a job keeps the label its owner set itself", () => {
	const list = helperList(undefined, { read: () => ({ jobs: [{ id: "j1", label: "Lint", command: "npm run lint", status: "running" }] }) });
	assert.deepEqual(list, [{ kind: "job", id: "j1", status: "running", label: "Lint" }]);
	// gentle-pi's own placeholder labels mean the job never got one of its own: never shown as they are.
	for (const label of ["Background job", "Background monitor"]) {
		const said = helperList(undefined, { read: () => ({ jobs: [{ id: "j1", label, command: "x", status: "running" }] }) });
		assert.equal(said[0].label, "Job en segundo plano");
	}
	// A job with no id or no status cannot be shown or stopped: it is left out.
	assert.deepEqual(helperList(undefined, { read: () => ({ jobs: [{ label: "x", status: "running" }, { id: "j1" }] }) }), []);
});

test("a cancel command stops the helper it names, in its own registry", async () => {
	const agents = fakeAgentsService([{ id: "t1", agent: "reviewer", status: "running" }]);
	const jobs = fakeJobsService(["running"]);
	const request = fakeRequest([{ command: { kind: "subagent", id: "t1" } }, { command: null }]);
	const { pi } = loaded(
		HYDRO,
		{ "gentle:desktop:jobs-service": [jobs], "gentle:desktop:agents-service": [agents] },
		request,
	);
	pi.fire("session_start", {}, { mode: "tui" });
	await tick();
	assert.deepEqual(agents.cancelled, ["t1"], "a subagent is stopped in the agents registry");
	assert.ok(request.calls.length >= 2, "and the list is reported again at once");
	assert.deepEqual(request.calls[1].body.helpers[0].id, "t1");
});

test("a command naming no known helper is ignored", async () => {
	for (const command of [{ kind: "other", id: "t1" }, { kind: "job" }, { kind: "job", id: "" }, null, "j1"]) {
		const agents = fakeAgentsService();
		const jobs = fakeJobsService(["running"]);
		const request = fakeRequest([{ command }, { command: null }]);
		const { pi } = loaded(HYDRO, { "gentle:desktop:jobs-service": [jobs], "gentle:desktop:agents-service": [agents] }, request);
		pi.fire("session_start", {}, { mode: "tui" });
		await tick();
		assert.deepEqual(agents.cancelled, []);
	}
});

test("only polls while a helper owner answered, and stops when the session shuts down", async () => {
	// Nobody answered: nothing to list and nothing to cancel.
	const quiet = loaded(HYDRO);
	quiet.pi.fire("session_start", {}, { mode: "tui" });
	assert.equal(quiet.request.calls.length, 0);
	// An owner that is not gentle-pi's is no owner.
	const impostor = { schema: "someone-elses/v1", read: () => ({ jobs: [] }), observe: () => {}, cancel: () => {} };
	const foreign = loaded(HYDRO, { "gentle:desktop:jobs-service": [impostor] });
	foreign.pi.fire("session_start", {}, { mode: "tui" });
	assert.equal(foreign.request.calls.length, 0);
	// A real one: one request at a time, aborted when the session ends.
	const agents = fakeAgentsService([]);
	const live = loaded(HYDRO, { "gentle:desktop:agents-service": [agents] }, fakeRequest([{ command: null }, { command: null }]));
	live.pi.fire("session_start", {}, { mode: "tui" });
	assert.equal(live.request.calls.length, 1);
	const signal = live.request.calls[0].signal;
	assert.equal(signal.aborted, false);
	live.pi.fire("session_shutdown", {}, { mode: "tui" });
	assert.equal(signal.aborted, true);
	await tick();
	assert.equal(live.request.calls.length, 1, "nothing is asked after the session ended");
});

test("a new session looks for the registries again", async () => {
	const first = fakeAgentsService([{ id: "t1", agent: "reviewer", status: "running" }]);
	const second = fakeAgentsService([{ id: "t2", agent: "tester", status: "running" }]);
	const request = fakeRequest([{ command: null }, { command: null }, { command: null }]);
	const { pi } = loaded(HYDRO, { "gentle:desktop:agents-service": [first, second] }, request);
	pi.fire("session_start", {}, { mode: "tui" });
	await tick();
	assert.equal(request.calls[0].body.helpers[0].id, "t1");
	// `/new`: the session before it is over, and the new one has its own registries.
	pi.fire("session_shutdown", {}, { mode: "tui" });
	pi.fire("session_start", {}, { mode: "tui" });
	await tick();
	assert.equal(request.calls.some((c) => c.body.helpers[0]?.id === "t2"), true, "the new session's subagent is listed");
});

test("a poll that fails stops quietly, and never reaches the agent", async () => {
	const agents = fakeAgentsService([]);
	const request = async () => {
		throw new Error("down");
	};
	const { pi } = loaded(HYDRO, { "gentle:desktop:agents-service": [agents] }, request);
	assert.doesNotThrow(() => pi.fire("session_start", {}, { mode: "tui" }));
	await tick();
	assert.doesNotThrow(() => pi.fire("agent_settled", {}, { mode: "tui" }));
});

test("a poll answers one command at a time from the daemon", async () => {
	const controller = new AbortController();
	const asked = [];
	const answers = [{ command: { kind: "job", id: "j1" } }, { command: null }];
	const stopped = [];
	await pollHelpers({
		url: "http://127.0.0.1:7420/api/hooks/pi/helpers",
		headers: {},
		list: () => [{ kind: "job", id: "j1", status: "running", label: "Job en segundo plano" }],
		cancel: (command) => stopped.push(command),
		stop: controller.signal,
		request: async (url, headers, body) => {
			asked.push({ url, body });
			return answers[asked.length - 1];
		},
		pause: async () => controller.abort(),
	});
	assert.deepEqual(stopped, [{ kind: "job", id: "j1" }]);
	assert.equal(asked.length, 2);
	assert.deepEqual(asked[0].body.helpers[0].id, "j1");
});

test("reports only how many background jobs run, never what they are", () => {
	const service = fakeJobsService([]);
	const { pi, sent } = loaded(HYDRO, { "gentle:desktop:jobs-service": [service] });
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
	const { pi, sent } = loaded(HYDRO, { "gentle:desktop:jobs-service": [impostor, incomplete, service] });
	const tui = { mode: "tui" };
	const jobsAsked = () => pi.tasks.filter((t) => t.name === "gentle:desktop:jobs-service").length;
	pi.fire("session_start", {}, tui);
	pi.fire("agent_start", {}, tui);
	// The owner loads after this hook: asked again on every settle until it answers.
	pi.fire("agent_settled", {}, tui);
	pi.fire("agent_settled", {}, tui);
	assert.equal(jobsAsked(), 3);
	service.change("running");
	assert.deepEqual(sent.at(-1).body, { event: "jobs", running: 1, mode: "tui" });
	assert.equal(sent.filter((s) => s.body.event === "jobs").length, 1);
	// Found once: no more asking.
	pi.fire("agent_settled", {}, tui);
	assert.equal(jobsAsked(), 3);
});

test("reports a job that is already running when the registry is found", () => {
	const service = fakeJobsService(["running"]);
	const { pi, sent } = loaded(HYDRO, { "gentle:desktop:jobs-service": [service] });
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

/** Lets the poll's promises settle (no timers: the pause is the test's own). */
const tick = async () => {
	for (let i = 0; i < 8; i++) await Promise.resolve();
};

test("summaries are short", () => {
	assert.deepEqual(summarize({ path: "a".repeat(3000), cmd: ["git", "status", 1] }), { cmd: "git status", path: "a".repeat(1024) });
	assert.equal(summarize(null), undefined);
	assert.equal(lastAssistantText([{ role: "assistant", content: "  " }]), undefined);
	assert.equal(lastAssistantText([{ role: "assistant", content: "ok" }, { role: "user", content: "x" }]), "ok");
});

/** A body as it goes on the wire: `JSON.stringify` drops what the event did not name. */
const wire = (sent) => JSON.parse(JSON.stringify(sent.body));

/** A gentle-shell notification-source payload: only its content-free fields are ever read. */
function notificationSource(source, event, extra = {}) {
	return {
		source,
		event,
		producerId: "p1",
		sessionId: "s1",
		parentSessionId: "s1",
		runId: "r1",
		sequence: 1,
		occurredAt: 1,
		prompt: "private-prompt",
		label: "private-label",
		...extra,
	};
}

test("reports how the run ended, and says nothing for an older Pi", () => {
	const { pi, sent } = loaded(HYDRO);
	const tui = { mode: "tui" };
	const settled = () => {
		pi.fire("agent_settled", {}, tui);
		return wire(sent.at(-1));
	};
	pi.fire("session_start", {}, tui);
	pi.fire("agent_start", {}, tui);
	// Observing the settle boundary never changes it.
	assert.equal(pi.fire("agent_before_settle", { outcome: "error", entries: [], continue: false }, tui), undefined);
	assert.deepEqual(settled(), { event: "agent_settled", outcome: "error", mode: "tui" });
	// A cancelled run skips `agent_before_settle` and says so on `agent_settled`.
	pi.fire("agent_start", {}, tui);
	pi.fire("agent_before_settle", { outcome: "completed" }, tui);
	pi.fire("agent_settled", { aborted: true }, tui);
	assert.deepEqual(wire(sent.at(-1)), { event: "agent_settled", outcome: "aborted", mode: "tui" }, "aborted wins over what the boundary said");
	// Completed, and an older Pi (or extension) that never names an outcome: the report is the one it always was.
	pi.fire("agent_start", {}, tui);
	pi.fire("agent_before_settle", { outcome: "completed" }, tui);
	assert.deepEqual(settled(), { event: "agent_settled", outcome: "completed", mode: "tui" });
	// A new turn never inherits the last one's outcome.
	pi.fire("agent_before_settle", { outcome: "error" }, tui);
	pi.fire("agent_start", {}, tui);
	assert.deepEqual(settled(), { event: "agent_settled", mode: "tui" });
	pi.fire("agent_before_settle", { outcome: "surprising" }, tui);
	assert.deepEqual(settled(), { event: "agent_settled", mode: "tui" }, "an outcome hydrod does not know says nothing");
});

test("a quit says the session ended and any other shutdown says nothing", () => {
	const { pi, sent } = loaded(HYDRO);
	const tui = { mode: "tui" };
	pi.fire("session_start", {}, tui);
	const n = sent.length;
	// A reload, a new session, a resume or a fork go on reporting: only quitting ends this agent.
	for (const reason of ["reload", "new", "resume", "fork"]) pi.fire("session_shutdown", { reason }, tui);
	assert.equal(sent.length, n);
	pi.fire("session_shutdown", { reason: "quit" }, tui);
	assert.deepEqual(wire(sent.at(-1)), { event: "session_shutdown", reason: "quit", mode: "tui" });
	// The teardown took the subscriptions with it, so a later session's channels report nothing twice.
	assert.equal(pi.subscribers("herdr:blocked"), 0);
	assert.equal(pi.subscribers("gentle-pi:notification:source"), 0);
});

test("a blocked agent waits on what it blocks on, in Spanish", () => {
	const { pi, sent } = loaded(HYDRO);
	pi.fire("session_start", {}, { mode: "tui" });
	assert.equal(pi.subscribers("herdr:blocked"), 1, "the blocked channel is the main waiting signal");
	const blocked = (event) => pi.bus("herdr:blocked", event);
	const n = sent.length;
	blocked({ active: true, label: "Choice awaiting input" });
	assert.deepEqual(wire(sent.at(-1)), { event: "blocked_start", message: "Esperando tu elección", mode: "tui" });
	// gentle-ai counts active/inactive edges: a repeat is not a second question, and it says nothing.
	blocked({ active: true, label: "Review authorization awaiting input" });
	assert.equal(sent.length, n + 1);
	blocked({ active: false });
	assert.deepEqual(wire(sent.at(-1)), { event: "blocked_end", mode: "tui" });
	for (const [label, message] of [
		["Guarded command confirmation", "Confirmación de comando"],
		["Questionnaire awaiting input", "Esperando tus respuestas"],
		["Review authorization awaiting input", "Autorización de revisión"],
		// A label this extension does not know, or none at all: never English in the console.
		["Something the future added", "Esperando tu respuesta"],
		[undefined, "Esperando tu respuesta"],
	]) {
		blocked({ active: true, ...(label === undefined ? {} : { label }) });
		assert.deepEqual(wire(sent.at(-1)), { event: "blocked_start", message, mode: "tui" }, String(label));
		blocked({ active: false });
	}
	// A payload that names no state is not an edge.
	const m = sent.length;
	blocked({});
	blocked(undefined);
	assert.equal(sent.length, m);
});

test("a subagent asking its parent waits for the user, and only content-free fields leave", () => {
	const { pi, sent } = loaded(HYDRO);
	pi.fire("session_start", {}, { mode: "tui" });
	assert.equal(pi.subscribers("gentle-pi:notification:source"), 1);
	const source = (event, taskId, status) => pi.bus("gentle-pi:notification:source", notificationSource("subagent", event, { taskId, status }));
	source("subagent.waiting", "t1", "waiting");
	assert.deepEqual(wire(sent.at(-1)), { event: "subagent_wait", mode: "tui" });
	// A second subagent asking while the first one still waits is not a second question.
	let n = sent.length;
	source("subagent.waiting", "t2", "waiting");
	assert.equal(sent.length, n, "one question, once");
	// One of them ends and the other one still waits: nothing to say.
	source("subagent.running", "t1", "running");
	assert.equal(sent.length, n);
	// The last one ends: the agent goes back to what it was doing.
	source("subagent.completed", "t2", "completed");
	assert.deepEqual(wire(sent.at(-1)), { event: "subagent_done", mode: "tui" });
	// A status the extension already forgot, and the main agent's or the session's own events, say nothing.
	n = sent.length;
	source("subagent.failed", "gone", "failed");
	source("subagent.failed", undefined, "failed");
	pi.bus("gentle-pi:notification:source", notificationSource("main", "agent.completed"));
	pi.bus("gentle-pi:notification:source", notificationSource("session", "session.shutdown"));
	pi.bus("gentle-pi:notification:source", { source: "subagent" });
	pi.bus("gentle-pi:notification:source", undefined);
	assert.equal(sent.length, n, "only a subagent asking or being answered is worth a report");
	// Never a prompt, a label, a task id or a status: the whole report is those two words.
	const bodies = JSON.stringify(sent.map((s) => s.body));
	for (const privateText of ["private-", "t1", "t2", "waiting", "completed"]) assert.equal(bodies.includes(privateText), false, privateText);
});

test("compaction and provider limits are activity text, never a state of their own", () => {
	const { pi, sent } = loaded(HYDRO);
	pi.fire("session_start", {}, { mode: "tui" });
	// Observing a compaction never changes it: the boundary handler returns nothing at all.
	assert.equal(pi.fire("session_before_compact", { reason: "threshold", willRetry: true }, { mode: "tui" }), undefined);
	assert.equal(pi.fire("session_before_compact", { reason: "manual" }, { mode: "tui" }), undefined);
	assert.deepEqual(wire(sent.at(-2)), { event: "compacting", mode: "tui" });
	pi.fire("session_compact", { reason: "threshold" }, { mode: "tui" });
	assert.deepEqual(wire(sent.at(-1)), { event: "compacting", mode: "tui" });
	let n = sent.length;
	// A compaction the user cancelled is not a failure.
	pi.fire("session_compact_failed", { reason: "threshold", aborted: true }, { mode: "tui" });
	assert.equal(sent.length, n);
	pi.fire("session_compact_failed", { reason: "overflow", errorMessage: "boom" }, { mode: "tui" });
	assert.deepEqual(wire(sent.at(-1)), { event: "activity", message: "Falló la compactación", mode: "tui" });
	n = sent.length;
	pi.fire("after_provider_response", { status: 200 }, { mode: "tui" });
	pi.fire("after_provider_response", { status: 302 }, { mode: "tui" });
	pi.fire("after_provider_response", {}, { mode: "tui" });
	assert.equal(sent.length, n, "an answer that worked is not worth a report");
	for (const status of [429, 500, 503, 529]) {
		pi.fire("after_provider_response", { status }, { mode: "tui" });
		assert.deepEqual(wire(sent.at(-1)), { event: "activity", message: "Límite del proveedor, reintentando", mode: "tui" }, String(status));
	}
});

test("a todo update says how many tasks are done", () => {
	const { pi, sent } = loaded(HYDRO);
	pi.fire("session_start", {}, { mode: "tui" });
	const end = (event) => pi.fire("tool_execution_end", { isError: false, result: {}, ...event }, { mode: "tui" });
	end({ toolCallId: "a", toolName: "todo", result: { details: { gentleTodo: { tasks: [{ status: "done" }, { status: "done" }, { status: "pending" }] } } } });
	assert.deepEqual(wire(sent.at(-1)), { event: "activity", message: "Todos 2/3", mode: "tui" });
	const n = sent.length;
	// Another tool, a failed todo, an empty list and a result without tasks say nothing.
	end({ toolCallId: "b", toolName: "bash" });
	end({ toolCallId: "c", toolName: "todo", isError: true, result: { details: { gentleTodo: { tasks: [{ status: "done" }] } } } });
	end({ toolCallId: "d", toolName: "todo", result: { details: { gentleTodo: { tasks: [] } } } });
	end({ toolCallId: "e", toolName: "todo", result: { details: {} } });
	end({ toolCallId: "f", toolName: "todo" });
	assert.equal(sent.length, n);
});

