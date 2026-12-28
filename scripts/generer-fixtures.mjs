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

// Les boissons : catalogues, trames qui agissent et propriétés lues.
{
  const B = await importer("beverages.ts"), P = await importer("profiles.ts"), I = await importer("ingredients.ts");
  const { encodeDispense, actionPreparer, MODE } = await importer("trame-boisson.ts");
  const { encodeRecipeBounds } = await importer("trame-bornes.ts");
  const { identify } = await importer("machine-models.ts");
  const hex = (o) => Buffer.from(o).toString("hex");
  const essai = (f) => { try { return f(); } catch { return null; } };

  const boissons = {}, modeles = {};
  for (const cle of [...B.MODEL_KEYS, "00000", ""]) {
    const c = B.catalogFor(cle);
    modeles[cle] = { cle: c.key, repli: c.fallback, profils: c.model.nProfiles, ids: c.beverages.map((b) => b.id).join(" "), ingredients: c.beverages.map((b) => b.ingredients.join(",")).join(" ") };
    for (const b of c.beverages) boissons[b.id] = [b.label, b.slug, b.category, b.unaddressable, b.bounds, ...[1, 2, 5].map((p) => c.profileProp(b, p))];
  }
  const parametres = Array.from({ length: 41 }, (_, id) => { const i = B.paramInfo(id); return [i.name, i.label, i.unit, i.kind]; });

  // Refus compris : attendu nul quand l'encodeur d'origine lève.
  const recettes = [
    [], [{ id: 1, value: 40 }], [{ id: 1, value: 0 }, { id: 2, value: 255 }], [{ id: 1, value: 65535 }, { id: 9, value: 256 }, { id: 15, value: 1 }],
    [{ id: 12, value: 1 }, { id: 9, value: 120 }], [{ id: 12, value: 0 }, { id: 9, value: 120 }], [{ id: 2, value: 256 }], [{ id: 27, value: 3 }, { id: 1, value: 80 }, { id: 2, value: 3 }, { id: 24, value: 1 }, { id: 25, value: 1 }],
  ];
  const preparations = [];
  for (const [boisson, profil] of [[1, 1], [10, 2], [10, 3], [235, 5], [255, 63], [1, 64]])
    for (const reglages of recettes)
      preparations.push({ boisson, profil, reglages, trame: essai(() => hex(encodeDispense(boisson, profil, MODE.START, actionPreparer(reglages), reglages).bytes)) });
  const arrets = [[1, 1], [26, 5], [235, 2], [1, 64]].map(([boisson, profil]) => ({ boisson, profil, trame: essai(() => hex(encodeDispense(boisson, profil, MODE.STOPV2, 2, []).bytes)) }));
  // Ces trois-là ne vivent que dans le serveur, qui ne s'importe pas : on évalue ses propres lignes.
  const serveur = readFileSync(join(source, "server.ts"), "utf8");
  const duServeur = (nom) => new Function("seal", "return " + serveur.match(new RegExp("^const " + nom + " = (.*);$", "m"))[1])((o) => sceller([...o]));

  // Captures publiées par le dépôt d'origine, puis trames fabriquées ; les noms sont fictifs.
  const captures = readFileSync(join(source, "scripts/verif-transfert.ts"), "utf8").match(/const TRAMES[^{]*\{([\s\S]*?)\n\};/)[1];
  const profilLu = readFileSync(join(source, "scripts/verif-surfaces.ts"), "utf8").match(/\bd0(?: [0-9a-f]{2}){8,}/)[0].replaceAll(" ", "");
  const reelles = new Set([...[...captures.matchAll(/"([A-Za-z0-9+/=]{12,})"/g)].map((m) => hex(Buffer.from(m[1], "base64"))), profilLu]);
  if (reelles.size < 6) throw new Error("captures de recettes introuvables");
  const trame = (cmd, ...o) => { const t = [0xd0, 0, cmd, 0xf0, ...o, 0, 0]; t[1] = t.length - 1; return sceller(t); };
  const nom = (n, icone) => { const b = Buffer.alloc(21); for (let i = 0; i < n.length; i++) b.writeUInt16BE(n.charCodeAt(i), i * 2); b[20] = icone; return [...b]; };
  const serie = (s) => trame(0xa1, 0, 205, ...Buffer.from(s, "latin1"));
  const proprietes = [
    ...[...reelles].map((t) => ["p", [...Buffer.from(t, "hex")]]),
    ["horodatée", [...encodeRecipeBounds(1, [{ id: 1, min: 20, def: 40, max: 180 }, { id: 2, min: 0, def: 3, max: 5 }]).bytes, 1, 2, 3, 4]],
    ["désalignée", trame(0xb0, 1, 1, 0, 20, 0, 40, 0, 180, 2, 0)],
    ["valeurs", trame(0xa6, 3, 10, 1, 0, 40, 9, 1, 0x2c, 12, 1, 25, 1)],
    ["valeurs désalignées", trame(0xa6, 1, 1, 1, 0)],
    ["d034_profiles_1_3", trame(0xa4, 1, 3, ...nom("Alix", 3), ...nom("", 0), ...nom("Āé 10 car.", 19))],
    ["d035_profiles_4_5", trame(0xa4, 4, 5, ...nom("Profil 4", 1), ...nom("  ", 2))],
    ["moins de noms qu'annoncé", trame(0xaa, 1, 3, ...nom("Matin", 7))],
    ["plus de noms qu'annoncé", trame(0xaa, 4, 4, ...nom("Midi", 7), ...nom("Soir", 8))],
    ["noms à l'envers", trame(0xaa, 3, 1, ...nom("Midi", 7))],
    ["d261_1_rec_priority", trame(0xa8, 1, 7, 1, 200, 230)],
    ["d270_serialnumber", serie("X17055ABCDEFGHIJK96 ")],
    ["d270_serialnumber", serie("X1705")],
    ["d270_serialnumber", serie("X170A5ABCDEFGHIJK96")],
    ["d270_serialnumber", [0xd0, 1, 2]],
  ];
  for (const abimee of [[...encodeRecipeBounds(1, [{ id: 1, min: 20, def: 40, max: 180 }]).bytes], trame(0xa6, 1, 1, 1, 0, 40), trame(0xa4, 1, 1, ...nom("Alix", 3)), trame(0xa8, 1, 7, 1, 200)]) {
    proprietes.push(["tronquée", abimee.slice(0, -3)]);
    proprietes.push(["corrompue", abimee.map((o, i) => (i === 6 ? o ^ 1 : o))]);
  }
  const decoder = (n, b64) => {
    if (n === "d270_serialnumber") { const r = identify(b64); return r.ok ? { kind: "serialNumber", serial: r.serial, machineName: r.machineName, modelKey: r.modelKey, hex: r.hex } : null; }
    const cmd = Buffer.from(b64, "base64")[2];
    if (cmd === 0xa4 || cmd === 0xaa) { const r = P.decodeNames(b64); return { kind: cmd === 0xa4 ? "profileNames" : "customNames", first: r.first, last: r.last, stride: r.stride, offset: r.offset, exact: r.exact, entries: r.entries, hex: r.hex }; }
    if (cmd === 0xa8) { const r = P.decodePriorities(b64); return { kind: "priority", profileId: r.profileId, beverageIds: r.beverageIds, hex: r.hex }; }
    const r = B.decodeRecipeProperty(b64);
    return { kind: r.kind, beverageId: r.beverageId, profileId: r.kind === "values" ? r.profileId : null, exact: r.exact, params: r.params, hex: r.hex };
  };
  const composables = [...reelles].map((t) => Buffer.from(t, "hex")).filter((t) => t[2] === 0xb0).map((t) => { const v = t.toString("base64"); return { valeur: v, attendu: I.composable(B.decodeRecipeBounds(v).params) }; });
  ecrire("boissons.json", {
    modeles, boissons, parametres, preparations, arrets, composables,
    allumer: hex(duServeur("frameTurnOn")()), eteindre: hex(duServeur("frameTurnOff")()),
    profils: [1, 5, 255].map((p) => [p, hex(duServeur("frameSendProfile")(p))]),
    familles: P.ALL_PROFILE_PROPS.map((p) => [p.prop, p.kind, p.profileId ?? null]),
    proprietes: proprietes.map(([n, octets]) => { const valeur = Buffer.from(octets).toString("base64"); return { nom: n, valeur, attendu: essai(() => decoder(n, valeur)) }; }),
  });
}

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
