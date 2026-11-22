// The project skills in .agents/skills (agent-skills.md, T6): each SKILL.md stays loadable and short, its pointers
// resolve, and every guide names the same known load-sensitive tests.
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const skills = join(root, ".agents", "skills");
const names = readdirSync(skills, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name);
const read = (...parts: string[]) => readFileSync(join(root, ...parts), "utf8");
const skill = (name: string) => read(".agents", "skills", name, "SKILL.md");

/** The value of a one-line frontmatter field, without its quotes. */
function field(text: string, key: string): string | undefined {
  const front = /^---\r?\n([\s\S]*?)\r?\n---/.exec(text)?.[1] ?? "";
  const line = front.split(/\r?\n/).find((l) => l.startsWith(`${key}:`));
  return line?.slice(key.length + 1).trim().replace(/^"(.*)"$/, "$1");
}

const FLAKY = ["closing_a_console_kills_children_whose_parent_already_exited", "the_hook_command_posts_stdin_to_the_consoles_daemon"];

test("there are the five Hydro skills", () => {
  assert.deepEqual([...names].sort(), ["hydro-architecture", "hydro-daemon", "hydro-design", "hydro-desktop", "hydro-mobile"]);
});

for (const name of names) {
  test(`${name}: frontmatter name is its directory and the description starts with "Trigger:"`, () => {
    const text = skill(name);
    assert.equal(field(text, "name"), name);
    assert.match(field(text, "description") ?? "", /^Trigger:/);
  });

  test(`${name}: SKILL.md has at most 950 words`, () => {
    // As `wc -w` counts here: a lone symbol such as an em dash or an arrow is not a word.
    const words = skill(name).split(/\s+/).filter((w) => /[\x21-\x7e]/.test(w)).length;
    assert.ok(words <= 950, `${words} words`);
  });

  test(`${name}: every references/*.md it mentions exists`, () => {
    const mentioned = [...skill(name).matchAll(/(?:\.\.\/([a-z-]+)\/)?references\/([\w.-]+\.md)/g)];
    assert.ok(mentioned.length > 0, "no references mentioned");
    const missing = mentioned
      .map(([, other, file]) => join(".agents", "skills", other ?? name, "references", file))
      .filter((p) => !existsSync(join(root, p)));
    assert.deepEqual(missing, []);
  });
}

for (const doc of ["AGENTS.md", ".agents/skills/hydro-architecture/references/build-and-test.md", ".agents/skills/hydro-daemon/references/testing.md"]) {
  test(`${doc} names both known load-sensitive tests`, () => {
    const text = read(...doc.split("/"));
    assert.deepEqual(FLAKY.filter((t) => !text.includes(t)), []);
  });
}
