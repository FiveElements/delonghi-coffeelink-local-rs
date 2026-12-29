// Produit les vecteurs de référence du portage à partir du code TypeScript d'origine.
//
//   node scripts/generer-fixtures.mjs <chemin du dépôt delonghi-coffeelink-local>
//
// Les clés et aléas sont fictifs. Les trames sont les captures déjà publiées dans ce dépôt.
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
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

// Les profils de grains. Les constructeurs de trames vivent dans `server.ts`, qui démarre un serveur
// dès qu'on l'importe : on en extrait donc le texte, tel quel, pour l'exécuter seul.
{
  const B = await importer("bean-adapt.ts"), P = await importer("profiles.ts"), I = await importer("image-grains.ts");
  const texte = readFileSync(join(source, "server.ts"), "utf8").replaceAll("\r", "");
  const extraire = (motif) => { const m = motif.exec(texte); if (!m) throw new Error(`introuvable dans server.ts : ${motif}`); return m[0]; };
  const trames = new Function("encodeBeanName", stripTypeScriptTypes([
    /^function crc16\(.*$/m, /^function seal\(.*$/m, /^const frameSelectBean = .*$/m, /^const frameBeanSystem = .*$/m,
    /^function frameBeanSystemSave\([\s\S]*?^\}$/m,
  ].map(extraire).join("\n")) + "\nreturn { frameSelectBean, frameBeanSystem, frameBeanSystemSave };")(B.encodeBeanName);
  const hexa = (b) => Buffer.from(b).toString("hex").replace(/(..)/g, "$1 ").trim();
  const b64 = (octets) => Buffer.from(octets).toString("base64");
  const essayer = (f) => { try { return f(); } catch { return null; } };
  const suite = (a, b) => Array.from({ length: b - a + 1 }, (_, i) => a + i);

  const ecritures = [];
  const ecrire1 = (index, nom, reglages, visible = true) => ecritures.push({ index, nom, reglages, visible, trame: hexa(trames.frameBeanSystemSave(index, nom, ...reglages, visible)) });
  for (const m of suite(B.GRINDER_MIN, B.GRINDER_MAX)) for (const t of suite(B.TEMPERATURE_MIN, B.TEMPERATURE_MAX)) for (const a of suite(B.AROMA_MIN, B.AROMA_MAX)) ecrire1(1 + (m + t + a) % 5, "Grain A", [m, t, a]);
  const NOMS = ["", " ", "Été à l'œuvre", "vingt caractères ok!", "vingt et un caractères", "x".repeat(60), "咖啡", "☕🫘", "y".repeat(19) + "🫘", "y".repeat(18) + "🫘", "a\nb", "Ω".repeat(20)];
  for (const nom of NOMS) for (const visible of [true, false]) ecrire1(3, nom, [4, 3, 2], visible);

  // Réponses : l'écriture prolongée de l'octet « actif », puis des trames abîmées.
  const profil = (index, nom, r, visible, actif) => {
    const corps = [...trames.frameBeanSystemSave(index, nom, ...r, true).subarray(0, 49), visible, actif, 0, 0];
    corps[0] = 0xd0; corps[1] = 0x34; corps[2] = 0xba;
    const c = crcCcitt(corps); corps.splice(-2, 2, c >> 8, c & 0xff);
    return corps;
  };
  const refaire = (octets, f) => { const o = [...octets]; f(o); o[1] = o.length - 1; const c = crcCcitt(o); o.splice(-2, 2, c >> 8, c & 0xff); return o; };
  const bon = profil(2, "Grain B", [4, 3, 2], 1, 1);
  const profils = [
    ...NOMS.map((n, i) => profil(i % 6, n, [1 + i % 7, i % 6, 1 + i % 5], i % 3, i % 2)),
    profil(9, "  bords\t ", [255, 200, 0], 1, 7),
    bon, [...bon, 1, 2, 3, 4], bon.slice(0, 50), bon.slice(0, 52), bon.map((o, i) => (i === 45 ? 5 : o)),
    refaire(bon, (o) => (o[2] = 0xb0)), refaire(bon, (o) => o.splice(50, 1)), refaire(bon, (o) => o.splice(50, 0, 9)), [], [0xd0],
  ].map((o) => { const valeur = b64(o); return { valeur, attendu: essayer(() => P.decodeBeanSystem(valeur)) }; });

  // Les relevés réels de `verif-beansync.ts`, puis des formes qu'il faut refuser.
  const reels = [
    "d02fa10f01f40000002c000018db00002362000024540000000300000007000000000000000000000000000000001ff7",
    "d02fa10f01f40000002c000018db0000236200002454000000020000000000000000000000000000000000000000b8af",
    "d02fa10f01f40000002c000018c90000236f00002454000000030000001f00000000000000000000000000000000257d",
    "d01ba10f00cd32313730353544553231303331373430323936 00c36f".replace(" ", ""),
  ].map((h) => [...Buffer.from(h, "hex")]);
  const synchros = [
    ...reels, [...reels[0], 9, 9, 9, 9], reels[0].slice(0, 40), reels[0].map((o, i) => (i === 20 ? o ^ 1 : o)),
    refaire(reels[0], (o) => o.splice(26, 20)), refaire(reels[0], (o) => o.splice(22, 24)), refaire(reels[0], (o) => o.splice(26, 1)),
    refaire(reels[0], (o) => (o[2] = 0xa2)), refaire(reels[0], (o) => o.splice(4, 42)), refaire(reels[0], (o) => o.fill(0xff, 6, 46)), [],
  ].map((o) => {
    const valeur = b64(o);
    // Les champs que le serveur range dans sa base.
    return { valeur, attendu: essayer(() => { const { selected, ecoulementMs, espressos, mots, hex } = P.decodeBeanSync(valeur); return { selected, ecoulementMs, espressos, mots, hex }; }) };
  });

  const affinages = [];
  for (const actuels of [[4, 1, 3], [1, 0, 1], [7, 5, 5], [2, 4, 2], [0, 9, 0], [20, -3, 200]])
    for (const ecoulement of [0, 9, 9.99, 10, 15, 19.9, 20, 120])
      for (const crema of [0, 1, 2, 3, 4]) for (const gout of [1, 2, 3, 4])
        affinages.push({ actuels, ecoulement, crema, gout, attendu: essayer(() => B.computeBeanAdapt({ grinder: actuels[0], temperature: actuels[1], aroma: actuels[2] }, { flowTime: ecoulement, crema, taste: gout })) });
  const compositions = [];
  for (const melange of [0, 1, 2, 3]) for (const torrefaction of [0, 1, 2, 3, 4, 5]) compositions.push({ melange, torrefaction, attendu: essayer(() => B.composeGrainNeuf({ melange, torrefaction })) });

  const WEBP = b64([0x52, 0x49, 0x46, 0x46, 1, 2, 3, 4, 0x57, 0x45, 0x42, 0x50, 9, 9, 9]), PNG = "iVBORw0KGgo=", JPEG = "/9j/4AAQ";
  const lourd = (octets) => ({ url: `data:image/webp;base64,${WEBP}`, remplissage: octets - 15 });
  const photos = [
    { url: `data:image/webp;base64,${WEBP}` }, { url: `  DATA:Image/PNG;Base64,${PNG}\n` }, { url: `data:image/jpeg;base64,${JPEG}` },
    { url: "data:image/jpeg;base64,/9j/4A" }, { url: "data:image/jpeg;base64,/9j/4B==" }, { url: "data:image/jpeg;base64,/9j/\n 4AAQ" },
    { url: `data:image/png;base64,${JPEG}` }, { url: "data:image/webp;base64,UklGRgECAwRXQVZF" }, { url: "data:image/svg+xml;base64,PHN2Zz4=" },
    { url: "data:image/png;charset=x;base64,AAAA" }, { url: `data:image/png,${PNG}` }, { url: "data:;base64,AAAA" }, { url: "" }, { url: "photo.png" }, { url: "é" },
    { url: "data:image/png;base64," }, { url: "data:image/png;base64,*" }, { url: "data:image/png;base64,AAAAA" }, { url: "data:image/png;base64,AAA=A" }, { url: "data:image/png;base64,AA=" },
    lourd(I.TAILLE_MAX - 2), lourd(I.TAILLE_MAX + 1), lourd(I.TAILLE_MAX * 2 + 2),
  ].map((p) => {
    try {
      const { mime, bytes } = I.decoderDataUrl(p.url + "A".repeat((p.remplissage ?? 0) / 3 * 4));
      return { ...p, mime, taille: bytes.length, contenu: I.typeParOctets(bytes) };
    } catch (e) { return { ...p, erreur: e.message }; }
  });

  ecrire("grains.json", {
    bornes: [[B.GRINDER_MIN, B.GRINDER_MAX, true], [B.TEMPERATURE_MIN, B.TEMPERATURE_MAX, false], [B.AROMA_MIN, B.AROMA_MAX, true]].map(([min, max, verified]) => ({ min, max, verified })),
    lectures: suite(0, 9).map((i) => [i, hexa(trames.frameBeanSystem(i))]),
    selections: suite(1, 5).map((i) => [i, hexa(trames.frameSelectBean(i))]),
    ecritures, profils, synchros, affinages, compositions, photos,
  });
}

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
    const striker = /striker/i.test(String((cle ? B.modelSheet(cle) : null)?.appModelId ?? c.model.appModelId ?? ""));
    modeles[cle] = { cle: c.key, repli: c.fallback, striker, profils: c.model.nProfiles, ids: c.beverages.map((b) => b.id).join(" "), ingredients: c.beverages.map((b) => b.ingredients.join(",")).join(" ") };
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

// Les compteurs nommés, et les sommes de contrôle.
{
  const C = await importer("compteurs.ts"), P = await importer("profiles.ts"), B = await importer("beverages.ts");
  const hex = (o) => Buffer.from(o).toString("hex");
  // Ces fonctions ne vivent que dans le serveur, qui ne s'importe pas : on évalue ses propres lignes.
  const serveur = readFileSync(join(source, "server.ts"), "utf8");
  const fonction = (nom) => new Function("return " + stripTypeScriptTypes(serveur.match(new RegExp("^function " + nom + "\\([\\s\\S]*?^\\}", "m"))[0]))();
  const table = (nom) => new Function("return " + serveur.match(new RegExp("^const " + nom + "\\b[^=]*= (\\{[\\s\\S]*?^\\});", "m"))[1])();
  const trame = new Function("seal", "return " + serveur.match(/^const frameChecksums = (.*);$/m)[1])((o) => sceller([...o]))();

  const valeurs = ["314", "0", "-3", " 12 ", "9007199254740991", '{"espresso":12,"coffee":3}', '{"a":"4","b":"x"}', '{"a":true,"b":2}', '{"a":1.5}', '{"a":-1,"b":1}', '{"a":2.0}', "{}", '{"a":"x"}', "[1,2]", "{abc}", "3.5", "+3", "0x10", "1e3", "abc", "true", "null", "0BKiDwu4AAAjkS7A"];
  const decoder = (t) => { try { return P.decodeChecksums(Buffer.from(t).toString("base64")); } catch { return null; } };
  const somme = (n, ...reste) => { const t = [0xd0, 0, 0xa3, 0xf0, ...Array.from({ length: n }, (_, i) => [i, 255 - i]).flat(), 0xab, 0xcd, 0x12, 0x34, ...reste, 0, 0]; t[1] = t.length - 1; return sceller(t); };
  const abimee = somme(5); abimee[6] ^= 1;
  const autre = [...somme(5)]; autre[2] = 0xa2;
  const trames = [...[0, 1, 5, 10, 11].map((n) => somme(n)), somme(3, 9), [...somme(5), 1, 2, 3, 4], abimee, somme(5).slice(0, -1), sceller(autre), [0xd0, 5, 0xa3, 0xf0, 0, 0], []];
  const a = decoder(somme(5)), b = { ...decoder(somme(5)), names: 1, profiles: { ...a.profiles, 2: 7 } }, c = { ...a, customRecipes: 0, profiles: { 1: 1 } };
  const releves = [null, a, b, c, { names: a.names }];
  const paires = releves.flatMap((x) => releves.map((y) => [x, y])).filter(([, y]) => !y || y.profiles);
  const diff = fonction("diffChecksums"), stale = fonction("staleFromChecksums");
  ecrire("compteurs.json", {
    compteurs: Object.entries(C.COMPTEURS).map(([nom, i]) => [nom, { cle: i.key ?? null, boisson: i.beverageId ?? null, source: i.source, famille: i.famille, diviseur: i.divisor ?? null, unite: i.unit ?? null, libelle: i.beverageId ? B.beverageMeta(i.beverageId).label : null, slug: i.beverageId ? B.beverageMeta(i.beverageId).slug : null }]),
    portees: C.PORTEES,
    lectures: valeurs.map((v) => [v, C.lireCompteur(v)]),
    conversions: [0, 1, 99, 100, 101, 2000, 2469000, 4294967295].map((v) => [v, C.valeurAffichee("d553_water_tot_qty", v), C.valeurAffichee("d552_cnt_calc_tot", v)]),
    connus: Object.entries(table("STAT_MEANINGS")).map(([id, s]) => [Number(id), s.key, s.divisor ?? null]),
    mots: Object.entries(table("SYNC_MEANINGS")).map(([id, s]) => [Number(id), s.key, s.unit ?? null]),
    sommes: { demande: hex(trame), trames: trames.map((t) => ({ valeur: Buffer.from(t).toString("base64"), attendu: decoder(t) })), paires: paires.map(([avant, apres]) => ({ avant, apres, changes: diff(avant, apres), perimees: stale({ checksums: apres, checksumsAtImport: avant }) })) },
  });
}

// Les écritures dans les profils et les réglages. Les routes de `server.ts` décident de ce qui part :
// on exécute leur texte, tel quel, face à une fausse machine qui ne retient que la trame.
{
  const P = await importer("profiles.ts"), T = await importer("transfert.ts"), B = await importer("beverages.ts");
  const { encodeBeanName } = await importer("bean-adapt.ts");
  const { encodeDispense, MODE, ACT } = await importer("trame-boisson.ts");
  const { decodeSettings } = await importer("parametres.ts");
  const texte = readFileSync(join(source, "server.ts"), "utf8").replaceAll("\r", "");
  const extraire = (motif) => { const m = motif.exec(texte); if (!m) throw new Error(`introuvable dans server.ts : ${motif}`); return m[0]; };
  const fonction = (nom) => new RegExp(`^(async )?function ${nom}\\([\\s\\S]*?^\\}$`, "m");
  const table = (nom) => new RegExp(`^const ${nom}\\b[\\s\\S]*?^[\\]}];$`, "m");
  const S = new Function("encodeBeanName", "PROFILE_NAME_PROPS", "CUSTOM_NAME_PROPS", "STRIDE_CLASSIC", stripTypeScriptTypes([
    /^function crc16\(.*$/m, /^function seal\(.*$/m, fonction("frameSetNames"), fonction("frameSetFavorites"),
    /^const frameParamRead95 = [\s\S]*?;$/m, /^const frameParamWrite = [\s\S]*?;$/m, /^const MONITOR_MODES.*$/m, /^const frameMonitorMode.*$/m,
    table("REGLAGES"), /^const REGLAGE_PAR_CLE.*$/m, table("REGLAGE_PROPS"), fonction("readNames"),
    fonction("renameProfile"), fonction("setFavoriteProfile"), fonction("writeSettings"),
  ].map(extraire).join("\n")) + `
    const RANG = {}, datapointValue = (t) => t, startProgram = () => ({}), startImport = () => null, postLocalReg = async () => null, tacheRendue = () => ({}), noteReglages = () => {};
    return { frameSetNames, frameSetFavorites, frameParamRead95, frameParamWrite, frameMonitorMode, REGLAGES, REGLAGE_PROPS, renameProfile, setFavoriteProfile, writeSettings };`)(encodeBeanName, P.PROFILE_NAME_PROPS, P.CUSTOM_NAME_PROPS, P.STRIDE_CLASSIC);
  const hex = (o) => Buffer.from(o).toString("hex");
  const issue = async (f) => { try { const r = await f(); return { ...r, trame: r.frameHex.replaceAll(" ", "") }; } catch { return null; } };
  const catalog = B.catalogFor("17055");
  const machine = (modele = {}, reglages = {}) => ({
    gen: "classic", activeProfile: 1, catalog: { ...catalog, byId: catalog.byId, model: { ...catalog.model, ...modele } },
    store: { getMeta: () => reglages, machineView: () => ({ props: {} }) },
  });

  const noms = [], favoris = [];
  for (const kind of ["profile", "custom"]) for (const index of [0, 1, 3, 4, 5, 6, 7]) for (const name of ["Alix", "Été à l'œ", "dix-lettre", "onze-lettre", "Ω".repeat(10), "☕🫘", "y".repeat(8) + "🫘", "y".repeat(9) + "🫘", " a "]) {
    const icon = (index * 41) % 256;
    const r = await issue(() => S.renameProfile(machine(), { kind, index, name, icon }));
    noms.push({ kind, index, name, icon, trame: r?.trame ?? null, relue: r?.reread ?? null });
  }
  for (const [profileId, beverageIds] of [[1, [1]], [5, [7, 1, 200, 230]], [0, [1]], [6, [1]], [2, [99]], [3, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]], [3, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]]]) {
    const r = await issue(() => S.setFavoriteProfile(machine(), { profileId, beverageIds }));
    favoris.push({ profileId, beverageIds, trame: r?.trame ?? null });
  }

  const enregistrements = [];
  for (const [boisson, profil] of [[1, 1], [230, 5], [255, 63], [1, 64]]) for (const reglages of [[{ id: 1, value: 40 }], [{ id: 12, value: 1 }, { id: 9, value: 300 }, { id: 2, value: 5 }], [{ id: 1, value: 0 }, { id: 2, value: 255 }, { id: 15, value: 65535 }], [{ id: 2, value: 256 }]]) {
    let trame = null;
    try { trame = hex(encodeDispense(boisson, profil, MODE.DONTCARE, ACT.SAVE, reglages).bytes); } catch {}
    enregistrements.push({ boisson, profil, reglages, trame });
  }

  const PERSO = catalog.byId(230).ingredients, transferts = [];
  const r = (...couples) => couples.map(([id, value]) => ({ id, value }));
  for (const params of [r(), r([1, 40]), r([9, 100]), r([1, 0], [9, 0]), r([15, 200]), r([15, 200], [13, 3]), r([13, 3]), r([1, 40], [15, 200]), r([9, 100], [1, 40], [27, 2]), r([1, 40], [1, 50]),
    r([1, 40], [2, 4], [4, 0], [9, 100], [12, 0], [24, 1], [25, 1], [28, 2]), r([1, 40], [2, 255], [4, 0]), r([1, 900], [2, 3], [4, 0])])
    for (const cible of [PERSO, [15], [1, 2], []]) {
      const plan = T.planTransfert({ params, cibleParams: cible });
      transferts.push({ params, cible, attendu: { params: plan.params, retires: plan.retires, absents: plan.absents, raison: plan.raison } });
    }

  ecrire("profils.json", { noms, favoris, enregistrements, transferts, modes: [0, 1, 2].map((m) => hex(S.frameMonitorMode(m))) });

  const drapeaux = [...new Set(S.REGLAGES.flatMap((x) => [x.supporte, ...(x.bits ?? []).map((b) => b.supporte)]))].filter(Boolean);
  const tous = Object.fromEntries(drapeaux.map((d) => [d, true])), aucun = Object.fromEntries(drapeaux.map((d) => [d, false]));
  const ordres = [];
  const ordonner = async (modele, lue, corps) => {
    const r = await issue(() => S.writeSettings(machine(modele === "tous" ? tous : aucun, lue === null ? {} : { 63: { value: lue } }), corps));
    ordres.push({ modele, lue, corps, attendu: r && { addr: r.addr, value: r.value, trame: r.trame } });
  };
  for (const x of S.REGLAGES) if (!x.bits) for (const value of [x.min - 1, x.min, x.min + 1, x.max, x.max + 1, 1.5]) await ordonner("tous", null, { cle: x.cle, value });
  for (const b of S.REGLAGES.flatMap((x) => x.bits ?? [])) for (const on of [true, false]) for (const lue of [null, 0, 1, 4, 0x15, 0x3d, 0x80, 255]) await ordonner("tous", lue, { cle: b.cle, on });
  for (const cle of ["waterHardness", "temperature", "autoOff", "autoStartHour"]) await ordonner("aucun", 0, { cle, value: 1 });
  for (const cle of ["buzzer", "cupLight", "autoStart"]) await ordonner("aucun", 0, { cle, on: true });
  await ordonner("tous", 0, { cle: "inconnu", value: 1 });

  const trame = (...o) => { const t = [0xd0, 0, 0x95, 0x0f, ...o, 0, 0]; t[1] = t.length - 1; return sceller(t); };
  const bonne = trame(0, 61, 0, 0, 0, 2, 1, 2, 3, 4);
  const reponses = [
    bonne, [...bonne, 1, 2, 3, 4], bonne.slice(0, 12), bonne.map((o, i) => (i === 9 ? o ^ 1 : o)), trame(0, 63, 0, 0, 0, 0x14), trame(0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 1),
    trame(0, 63), trame(0, 63, 1, 2, 3), trame(0, 63, 0, 0, 0, 1, 9, 9), trame(), [0xd0, 5, 0x95], [], sceller([0xd0, 0x0b, 0xa2, 0x0f, 0, 61, 0, 0, 0, 2, 0, 0]),
  ].map((o) => { const valeur = Buffer.from(o).toString("base64"); let attendu = null; try { attendu = decodeSettings(valeur).entries.map((e) => [e.addr, e.value]); } catch {} return { valeur, attendu }; });
  ecrire("reglages.json", {
    table: S.REGLAGES.map((x) => ({ addr: x.addr, cle: x.cle, supporte: x.supporte, min: x.min, max: x.max, proprietes: S.REGLAGE_PROPS[x.addr] ?? null, bits: (x.bits ?? []).map((b) => [b.cle, b.bit, !!b.inverse, b.supporte]) })),
    lectures: [[50, 1], [64, 2], [999, 1], [1000, 255], [65535, 3]].map(([a, q]) => [a, q, hex(S.frameParamRead95(a, q))]),
    ecritures: [[50, 1], [63, 255], [999, 0], [1000, 256], [65535, 4294967295]].map(([a, v]) => [a, v, hex(S.frameParamWrite(a, v))]),
    ordres, reponses,
  });
}

// Le schéma d'une base neuve, tel que SQLite le conserve. Le module crée sa base à son chargement.
const jetable = mkdtempSync(join(tmpdir(), "schema-"));
process.env.DATA_DIR = jetable;
process.env.DATABASE_FILE = "";
const { forMachine } = await importer("store.ts");
const base = new DatabaseSync(join(jetable, "lan-server.db"));
ecrire("schema-v4.json", {
  version: base.prepare("PRAGMA user_version").get().user_version,
  objets: base.prepare("SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name").all(),
});

// Ce que chaque sorte de lecture laisse en base. Les lignes de `server.ts` qui rangent sont exécutées
// telles quelles, avec le vrai `store.ts` ; seule l'heure est figée.
{
  const P = await importer("profiles.ts"), { decodeSettings } = await importer("parametres.ts"), { identify, SERIAL_PROP } = await importer("machine-models.ts");
  const texte = readFileSync(join(source, "server.ts"), "utf8").replaceAll("\r", "");
  const extraire = (motif) => { const m = motif.exec(texte); if (!m) throw new Error(`introuvable dans server.ts : ${motif}`); return m[0]; };
  const propriete = (genre) => extraire(new RegExp(`^ *m\\.store\\.putProp\\((name|SERIAL_PROP), \\{ at: Date\\.now\\(\\), kind: "${genre}".*$`, "m"));
  const sortes = {
    synchro: "const sy = P.decodeBeanSync(value);" + propriete("beanSync"),
    grain: "const bs = P.decodeBeanSystem(value);" + propriete("beanSystem") + extraire(/m\.store\.putBeanSystem\(bs\);/),
    sommes: "const cs = P.decodeChecksums(value);" + extraire(/m\.store\.putChecksums\(cs\);/),
    reglages: "const st = decodeSettings(value);" + propriete("settings") + extraire(/noteReglages\(m, st\.entries, "propriété"\);/),
    trame: "const st = decodeSettings(value);" + extraire(/noteReglages\(m, st\.entries, "trame 0x95"\);/),
    ordre: "const r = P.decodePriorities(value);" + propriete("priority"),
    modele: "const r = identify(value);" + propriete("serialNumber") + extraire(/m\.store\.setMeta\("model", .*$/m),
  };
  const noter = stripTypeScriptTypes(extraire(/^function noteReglages\([\s\S]*?^\}$/m));
  const trame = (commande, ...o) => { const t = [0xd0, 0, commande, 0x0f, ...o, 0, 0]; t[1] = t.length - 1; return Buffer.from(sceller(t)).toString("base64"); };
  const nom = (n) => [...n.padEnd(20, "\0")].flatMap((c) => [0, c.charCodeAt(0)]);
  const lectures = {
    synchro: [["d260_beansystem_sync_par", trame(0xa1, 1, 244, ...[44, 6363, 9058, 9300, 3, 7, 0, 0, 0, 0].flatMap((v) => [0, 0, v >> 8, v & 0xff]))]],
    grain: [["d252_beansystem_2", trame(0xba, 2, ...nom("Maison"), 4, 3, 2, 0, 1, 1)]],
    // Deux relevés : le premier passe dans `checksumsPrev`.
    sommes: [["d272_checksums", trame(0xa3, 0, 1, 0, 2, 0, 3, 0, 4)], ["d272_checksums", trame(0xa3, 0, 1, 0, 9, 0, 3, 0, 5)]],
    reglages: [["d280_machine_sett", trame(0x95, 0, 63, 0, 0, 0, 0x14)], ["d281_machine_sett", trame(0x95, 0, 61, 0, 0, 0, 2)]],
    trame: [["data_response", trame(0x95, 0, 61, 0, 0, 0, 2)]],
    ordre: [["d261_1_rec_priority", trame(0xa8, 1, 7, 1, 200)]],
    modele: [[SERIAL_PROP, Buffer.concat([Buffer.alloc(6), Buffer.from("717072FICTIF0000012")]).toString("base64")]],
  };
  const heure = Date.now, bd = new DatabaseSync(join(jetable, "lan-server.db"));
  const cas = Object.entries(sortes).map(([sorte, code]) => {
    const ranger = new Function("m", "name", "value", "P", "decodeSettings", "identify", "SERIAL_PROP", `${noter}\n${code}`);
    for (const table of ["props", "bean_systems", "meta"]) bd.exec(`DELETE FROM ${table}`);
    const recues = lectures[sorte].map(([name, valeur], i) => {
      const at = 1700000000000 + i;
      Date.now = () => at;
      ranger({ store: forMachine("m1") }, name, valeur, P, decodeSettings, identify, SERIAL_PROP);
      return { nom: name, valeur, at };
    });
    Date.now = heure;
    const lignes = (sql) => bd.prepare(sql).all().map((l) => Object.entries(l).map(([c, v]) => (c === "data" || c === "value" ? JSON.parse(v) : v)));
    return { sorte, lectures: recues, lignes: {
      props: lignes("SELECT name, at, kind, data FROM props ORDER BY name"),
      grains: lignes("SELECT idx, at, data FROM bean_systems ORDER BY idx"),
      meta: lignes("SELECT key, value, at FROM meta ORDER BY key"),
    } };
  });
  bd.close();
  ecrire("enregistrement.json", cas);
}

base.close();
process.on("exit", () => { try { rmSync(jetable, { recursive: true, force: true }); } catch {} });
