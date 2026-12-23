export type ModProblem =
  | { kind: "unreadable"; file: string }
  | { kind: "missing"; mod: string; other: string; needs: string }
  | { kind: "old_fabric_api"; mod: string }
  | { kind: "wrong_minecraft"; mod: string; present: string }
  | { kind: "wrong_loader"; mod: string; needs: string; present: string }
  | { kind: "wrong_version"; mod: string; other: string; needs: string; present: string }
  | { kind: "breaks"; mod: string; other: string; present: string };

const HEADER = "Incompatible mods found!";
const REDACTED_VERSION = "<IP>";
const MOD = String.raw`Mod '(?<name>.+?)' \((?<id>[a-z][\w-]*)\) (?<version>\S+)`;
const OTHER = String.raw`(?:mod )?(?:'(?<otherName>.+?)' \((?<otherId>[\w-]+)\)|(?<bareId>[\w-]+))`;
const PRESENT = String.raw`present: (?<present>.+)!`;
const REQUIRES = new RegExp(`${MOD} requires (?<range>.+?) of ${OTHER}, (?:which is missing!|but only the wrong versions? (?:is|are) ${PRESENT})`);
const BREAKS = new RegExp(`${MOD} is incompatible with (?<range>.+?) of ${OTHER}, yet(?: a)? conflicting versions? (?:is|are) ${PRESENT}`);
const UNREADABLE = /Error reading fabric\.mod\.json file for mod at (.+?\.jar)\b/;

const dropsFabricAlias = (minecraft?: string | null) => Number.parseInt(minecraft ?? "", 10) >= 26;

const readableRange = (range: string) =>
  range
    .replace(/any version between (\S+) \((in|ex)clusive\) and (\S+) \((in|ex)clusive\)/g, (_, from, low, to, high) =>
      `${low === "in" ? "≥" : ">"} ${from}, ${high === "in" ? "≤" : "<"} ${to}`)
    .replace(/any version after (\S+)/g, "> $1")
    .replace(/any version before (\S+)/g, "< $1")
    .replace(/version (\S+) or later/g, "≥ $1")
    .replace(/version (\S+) or earlier/g, "≤ $1")
    .replace(/any (\S+) version/g, "$1")
    .replace(/any version/g, "")
    .replace(/version (\S+)/g, "$1")
    .replace(/ or /g, " / ");

const mentions = (text: string, id: string) => text.split(/[^\w-]+/).includes(id);

function problemIn(line: string, solution: string, minecraft?: string | null): ModProblem | null {
  const requires = REQUIRES.exec(line)?.groups;
  const found = requires ?? BREAKS.exec(line)?.groups;
  if (!found) return null;

  const otherId = found.otherId ?? found.bareId;
  if (solution && !mentions(solution, found.id) && !mentions(solution, otherId)) return null;

  const mod = found.version === REDACTED_VERSION ? found.name : `${found.name} ${found.version}`;
  const other = found.otherName ?? (otherId === "fabric" ? "Fabric API" : otherId);
  const { present } = found;
  if (!requires) return { kind: "breaks", mod, other, present };

  const needs = readableRange(found.range);
  if (!present) {
    if (otherId === "fabric" && dropsFabricAlias(minecraft)) return { kind: "old_fabric_api", mod };
    return { kind: "missing", mod, other, needs: `${other} ${needs}`.trim() };
  }
  if (otherId === "minecraft") return { kind: "wrong_minecraft", mod, present };
  if (otherId === "fabricloader") return { kind: "wrong_loader", mod, needs, present };
  return { kind: "wrong_version", mod, other, needs, present };
}

export function findModProblems(log: string, minecraft?: string | null): ModProblem[] {
  const start = log.lastIndexOf(HEADER);
  if (start < 0) return [];
  const report = log.slice(start);

  const unreadable = UNREADABLE.exec(report);
  if (unreadable) return [{ kind: "unreadable", file: unreadable[1].split(/[\\/]/).pop()! }];

  const [solution, details] = report.includes("More details:") ? report.split("More details:", 2) : ["", report];
  const lines = [...new Set(details.split("\n"))];
  const all = (hint: string) => lines.flatMap((line) => problemIn(line, hint, minecraft) ?? []);
  const relevant = all(solution);
  return relevant.length > 0 ? relevant : all("");
}
