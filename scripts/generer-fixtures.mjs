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

// L'ordonnanceur, sur des opérations tirées au hasard (graine fixe) : ce qu'il rend, et son état s'il
// a changé. Le portage doit suivre pas à pas.
const T = await importer("tasks.ts");
let graine = 20261228;
const hasard = (n) => {
  graine = Math.imul(graine ^ (graine >>> 15), 1 | graine);
  graine ^= graine + Math.imul(graine ^ (graine >>> 7), 61 | graine);
  return ((graine ^ (graine >>> 14)) >>> 0) % n;
};
const COMMANDES = [0x75, 0xa2, 0xa3];
const resume = (v) => [
  [v.encours, ...v.attente].filter(Boolean).map((t) => [t.id, t.etat, t.rang, t.faits, t.total, t.nonLus, t.pasCourant, t.repris].join("/")).join(" "),
  v.finies.map((t) => [t.id, t.etat, t.repetitions, t.motif].join("/")).join(" "),
].join(" | ");
const sansI18n = (v) => JSON.parse(JSON.stringify(v, (c, x) => (c === "i18n" ? undefined : x)));
const scenarios = [];
// Le hasard n'atteint presque jamais une préparation coupée par un arrêt puis conclue : écrit à la main.
const COUPURE = [{ rang: 1 }, "servir", { rang: 0 }, "servir", "contact", "tic", "tic"];
// Ni une file pleine, qui refuse tout sauf un arrêt.
const REMPLISSAGE = [...Array(33).fill({ rang: 1 }), { rang: 0 }];
const ECRITS = [COUPURE, REMPLISSAGE];
for (let s = 0; s < 8 + ECRITS.length; s++) {
  const ecrit = ECRITS[s - 8];
  const file = T.nouvelleFile();
  let a = 1000, n = 0, avant = "";
  // Certains scénarios remplissent la file, d'autres la laissent se vider.
  const enfilements = 2 + (s % 4) * 2;
  const etapes = [];
  for (let i = 0; i < (ecrit?.length ?? 200); i++) {
    const impose = ecrit?.[i];
    a += impose ? 11000 : hasard(40) === 0 ? 26000 : hasard(8) === 0 ? 9000 : hasard(2500);
    const op = { a };
    const tirage = impose ? (impose === "servir" ? 10 : impose === "contact" ? 13 : impose === "tic" ? 17 : 0) : hasard(20);
    if (tirage < enfilements) {
      const pas = Array.from({ length: impose ? 1 : 1 + hasard(3) }, () => {
        const nom = "p" + hasard(6), genre = impose ? 2 : hasard(3);
        return genre === 0 ? { nom, ms: 8000 } : { nom, ms: genre === 1 ? 12000 : 20000, type: genre === 1 ? "reponse" : "fenetre", cmd: COMMANDES[hasard(3)] };
      });
      op.enfiler = { label: "T" + ++n, rang: impose ? impose.rang : hasard(12) === 0 ? 0 : 1 + hasard(3), cle: !impose && hasard(2) ? "c" + hasard(5) : null, genre: hasard(2) ? "lecture" : "commande", pas };
      const t = T.tache({ ...op.enfiler, pas: pas.map((p) => (p.type ? T.pasTrame(p.nom, "AAA=", { attente: p.type, ms: p.ms, cmd: p.cmd }) : T.pasLecture(p.nom, p.ms))) });
      const r = T.enfiler(file, t, a);
      op.rend = r.ok ? `${r.tache.id} ${file.liste.indexOf(r.tache)}${r.fusion ? " fusion" : ""}` : "pleine";
    } else if (tirage < 13) {
      op.servir = true;
      const r = T.aServir(file, a);
      op.rend = r.quoi === "pas" ? `${r.tache.label} ${r.pas.nom}` : r.quoi;
    } else if (tirage < 15) {
      op.propriete = "p" + hasard(6);
      op.rend = String(!!T.reponse(file, { prop: op.propriete }, a));
    } else if (tirage < 17) {
      op.reponse = COMMANDES[hasard(3)];
      op.rend = String(!!T.reponse(file, { reponse: true, cmd: op.reponse }, a));
    } else if (tirage < 19 || hasard(4)) {
      op.tic = true;
      op.rend = T.tic(file, a).filter((e) => !e.silencieux).map((e) => [e.type, e.tache.id, e.pas?.nom ?? e.restantes ?? e.tache.motif].join(" ")).join(", ");
    } else {
      op.annuler = hasard(6) ? (file.liste[hasard(file.liste.length || 1)]?.id ?? "t0") : null;
      op.rend = String(T.annuler(file, op.annuler, "demandé", a).length);
    }
    const etat = resume(T.vue(file));
    if (etat !== avant) op.etat = avant = etat;
    etapes.push(op);
  }
  scenarios.push({ etapes, vue: sansI18n(T.vue(file)) });
}
writeFileSync(new URL("taches.json", sortie), "[\n" + scenarios.map((s) => `{"vue":${JSON.stringify(s.vue)},"etapes":[\n${s.etapes.map((e) => JSON.stringify(e)).join(",\n")}\n]}`).join(",\n") + "\n]\n");

const { decodeParameters } = await importer("parametres.ts");
const sceller = (octets) => { const c = crcCcitt(octets); octets.splice(-2, 2, c >> 8, c & 0xff); return octets; };
ecrire("parametres.json", {
  demandes: [[105, 1], [3000, 10], [65535, 255]].map(([id, qty]) => ({ id, qty, trame: sceller([0x0d, 0x08, 0xa2, 0x0f, id >> 8, id & 0xff, qty, 0, 0]) })),
  // La première est la seule réponse réelle conservée par le dépôt d'origine ; un datapoint traîne quatre octets d'horodatage.
  reponses: [
    [0xd0, 0x0b, 0xa2, 0x0f, 0x0b, 0xb8, 0x00, 0x00, 0x23, 0x91, 0x2e, 0xc0],
    [...sceller([0xd0, 0x11, 0xa2, 0x0f, 0x0b, 0xb8, 0, 0, 0x23, 0x91, 0, 105, 0xff, 0xff, 0xff, 0xff, 0, 0]), 1, 2, 3, 4],
  ].map((octets) => { const valeur = Buffer.from(octets).toString("base64"); return { valeur, attendu: decodeParameters(valeur).entries.map((e) => [e.id, e.value]) }; }),
});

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
