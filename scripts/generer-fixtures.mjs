// Produit les vecteurs de référence du portage à partir du code TypeScript d'origine.
//
//   node scripts/generer-fixtures.mjs <chemin du dépôt delonghi-coffeelink-local>
//
// Les clés et aléas sont fictifs. Les trames sont les captures déjà publiées dans ce dépôt.
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { pathToFileURL } from "node:url";

const source = process.argv[2];
if (!source) throw new Error("chemin du dépôt d'origine attendu");
const importer = (f) => import(pathToFileURL(join(source, "src/lib", f)).href);
const { makeLanSession } = await importer("lansession.ts");
const { decodeMonitor } = await importer("monitor.ts");
const { crcCcitt } = await importer("trame-bornes.ts");
const sortie = new URL("../fixtures/", import.meta.url);
mkdirSync(sortie, { recursive: true });
const ecrire = (nom, v) => writeFileSync(new URL(nom, sortie), JSON.stringify(v, null, 1) + "\n");

const echange = { cle_lan: "Y2xlLWZpY3RpdmUtcG91ci1sZXMtdGVzdHM=", random1: "abcdefghijklmnop", random2: "QRSTUVWXYZ012345", time1: "1703862334", time2: "1703862334123" };
const params = { lanKey: Buffer.from(echange.cle_lan, "utf8"), random1: echange.random1, random2: echange.random2, time1: echange.time1, time2: echange.time2 };
const charges = ["{}", '{"properties":[]}', '{"n":"café"}', JSON.stringify({ long: "x".repeat(200) }), '{"a":1}', '{"b":12}', '{"c":123}'];
const messages = (role) => {
  const s = makeLanSession({ ...params, role });
  return charges.map((data) => ({ data, corps: s.encapsulate(data) }));
};
ecrire("session.json", { echange, client: messages("client"), device: messages("device") });

const dossier = join(source, "scripts/captures");
const trames = new Set(["d0 12 75 0f 04 40 02 01 00 00 02 64 00 00 00 00 00 3f fa"]);
for (const f of readdirSync(dossier).sort()) for (const t of JSON.parse(readFileSync(join(dossier, f), "utf8"))) trames.add(t.raw);
// Trames fabriquées : tous les bits d'alarmes et de capteurs, puis une trame sans progression.
for (const octets of [
  [0xd0, 0x12, 0x75, 0x0f, 0x02, 0xff, 0xff, 0xff, 0xff, 7, 8, 50, 0xff, 0xff, 0, 0, 0, 0, 0],
  [0xd0, 0x0a, 0x75, 0x0f, 0x02, 0, 1, 8, 0, 0, 0],
]) {
  const crc = crcCcitt(octets);
  octets.splice(-2, 2, crc >> 8, crc & 0xff);
  trames.add(octets.map((o) => o.toString(16).padStart(2, "0")).join(" "));
}
ecrire("monitor.json", [...trames].map((hex) => {
  const valeur = Buffer.from(hex.replaceAll(" ", ""), "hex").toString("base64");
  return { valeur, attendu: decodeMonitor(valeur) };
}));

// Le schéma d'une base neuve, tel que SQLite le conserve. Le module crée sa base à son chargement.
const jetable = mkdtempSync(join(tmpdir(), "schema-"));
process.env.DATA_DIR = jetable;
process.env.DATABASE_FILE = "";
await importer("store.ts");
const base = new DatabaseSync(join(jetable, "lan-server.db"));
ecrire("schema-v4.json", {
  version: base.prepare("PRAGMA user_version").get().user_version,
  objets: base.prepare("SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name").all(),
});
base.close();
process.on("exit", () => { try { rmSync(jetable, { recursive: true, force: true }); } catch {} });
