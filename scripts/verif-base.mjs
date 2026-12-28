// Vérifie que Rust et Node.js partagent la même base sans rien perdre.
//
//   node scripts/verif-base.mjs <chemin du dépôt delonghi-coffeelink-local> [base à copier]
//
// Node crée et remplit une base (ou en copie une, sans jamais écrire dans l'originale), Rust la relit
// et la réécrit en entier, puis Node la rouvre avec son propre code. N'affiche que des décomptes.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { fileURLToPath, pathToFileURL } from "node:url";

const [source, originale] = process.argv.slice(2);
if (!source) throw new Error("chemin du dépôt d'origine attendu");
const racine = fileURLToPath(new URL("..", import.meta.url));
const dossier = mkdtempSync(join(tmpdir(), "verif-base-"));
const base = join(dossier, "lan-server.db");
const store = pathToFileURL(join(source, "src/lib/store.ts")).href;

/** Exécute `corps` dans un processus neuf, avec le module de stockage d'origine sous le nom `S`. */
const avecNode = (corps) => {
  const code = `const S = await import(${JSON.stringify(store)}); const r = await (async () => { ${corps} })(); console.log(JSON.stringify(r ?? null));`;
  const env = { ...process.env, DATA_DIR: dossier, DATABASE_FILE: "" };
  const sortie = execFileSync(process.execPath, ["--no-warnings", "--input-type=module", "-e", code], { env, encoding: "utf8" });
  return JSON.parse(sortie.trim().split("\n").pop());
};

/** Empreinte de chaque table, le JSON étant comparé en valeur et dans l'ordre de ses champs. */
const empreintes = () => {
  const db = new DatabaseSync(base, { readOnly: true });
  const tables = db.prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name").all();
  const vu = {};
  for (const { name } of tables) {
    const lignes = db.prepare(`SELECT * FROM "${name}"`).all().map((l) =>
      JSON.stringify(Object.entries(l).map(([c, v]) => {
        if (v instanceof Uint8Array) return [c, Buffer.from(v).toString("base64")];
        if (c === "data" || c === "value") try { return [c, JSON.parse(v)]; } catch {}
        return [c, v];
      })));
    vu[name] = `${lignes.length}:${createHash("sha256").update(lignes.sort().join("\n")).digest("hex")}`;
  }
  vu.integrite = db.prepare("PRAGMA integrity_check").get().integrity_check;
  vu.references = String(db.prepare("PRAGMA foreign_key_check").all().length);
  vu.version = String(db.prepare("PRAGMA user_version").get().user_version);
  db.close();
  return vu;
};

try {
  if (originale) {
    const db = new DatabaseSync(originale, { readOnly: true });
    db.prepare("VACUUM INTO ?").run(base);
    db.close();
    avecNode("return null"); // Met la copie au schéma courant si elle est plus ancienne.
  } else {
    avecNode(`
      const m = S.forMachine("m1");
      m.putProp("d302_monitor", { at: 1700000000001, kind: "monitor", valeur: "é ☕ 'x'", z: 1, a: [1.5, 1e-7, null, 12345678901234], b: { y: 1, x: 2 } });
      m.putProp("sans_genre", { at: 1700000000002, v: true });
      m.putStats([{ id: 200, value: 7 }, { id: 201, value: 9007199254740991 }]);
      m.putBeanSystem({ index: 2, nom: "Maison", inconnu: { gardé: true } });
      m.putChecksums({ a: 1 }); m.putChecksums({ a: 2 });
      m.putRecipe({ id: "r1", nom: "Ristretto", eau: 25 });
      m.putBeanImage("b1", "image/png", new Uint8Array([0, 1, 2, 255]));
      m.setMeta("machineIp", { value: "192.0.2.10", at: 1 });
      m.setLanKey("Y2xlLWZpY3RpdmU=", 42);
      const x = S.createMachine({ label: "Bureau" }); S.deleteMachine(S.createMachine().id);
      S.forMachine(x.id).setMeta("dsn", { value: "AC000W0TEST", at: 1 });
      S.setSetting("libre", { a: 1 });`);
  }
  const avant = empreintes();
  process.stdout.write(execFileSync("cargo", ["run", "-q", "-p", "coffeelink-store", "--example", "reecrire", "--", base], { cwd: racine, encoding: "utf8" }));
  const apres = empreintes();
  const node = avecNode("return S.listMachines().map((m) => ({ id: m.id, ...S.forMachine(m.id).counts(), vue: Object.keys(S.forMachine(m.id).machineView()).length }));");

  let ecarts = 0;
  for (const cle of new Set([...Object.keys(avant), ...Object.keys(apres)])) {
    const ok = avant[cle] === apres[cle];
    if (!ok) ecarts++;
    console.log(ok ? "  ok   " : "  ÉCART", cle, apres[cle]?.split(":")[0]);
  }
  console.log("Node rouvre la base :", node.map(({ vue: _, ...m }) => JSON.stringify(m)).join(" "));
  if (ecarts || apres.integrite !== "ok" || apres.references !== "0") process.exitCode = 1;
  console.log(process.exitCode ? "ÉCHEC" : "Aucune perte.");
} finally {
  rmSync(dossier, { recursive: true, force: true });
}
