# EVEShip.fit's Dogma Engine for Javascript

[![npm](https://img.shields.io/npm/v/%40eveshipfit%2Fdogma-engine.svg)](https://www.npmjs.com/package/@eveshipfit/dogma-engine)
[![Discord](https://img.shields.io/badge/Discord-Join-5865F2?logo=discord&logoColor=white)](https://discord.gg/S5V5BkvNf7)

This library calculates accurately statistics of an EVE Online ship fit.

The input are several data-files provided by EVE Online, together with a ship fit.
The output are all the Dogma attributes of the ship, its items and the character.

The engine is written in Rust and runs as WebAssembly, so everything is calculated in the browser; no server needed.

## Install

[`@eveshipfit/sde`](https://www.npmjs.com/package/@eveshipfit/sde) ships `sde.dat` in its `dist` folder; serve or bundle that file.

```bash
npm install @eveshipfit/dogma-engine @eveshipfit/sde
```

The package is an ES module with TypeScript types included, and it runs anywhere: under a bundler
(Vite, webpack, ...), from a CDN, or in a plain `<script type="module">`.

## Usage

The default export loads the WebAssembly and has to be awaited once before any other function is called.

```js
import wasmInit, {
  load_sde,
  import_fit,
  calculate,
  beacon,
  save_eft,
  save_esi_fitting,
  save_esf,
  save_esf_link,
  save_esf_binary,
} from "@eveshipfit/dogma-engine";

await wasmInit();

const sde = await fetch("/sde.dat").then((response) => response.arrayBuffer());
const buildNumber = load_sde(new Uint8Array(sde));

/* A fit as a user pastes it: EFT, DNA, esf/1 (as text or as an `esf1:` link), an ESI fitting or an ESI killmail.
 * It gets the module states an in-game import gives, which depend on the skills of the character. */
const imported = import_fit(text, { skills: { 3300: 5 } });
const fit = imported.fit; /* And imported.format tells which format it was. */

const calculation = calculate(fit);
/* Or if you want to know the source of the effects: */
const withSources = calculate(fit, { sources: true });
/* Or if you have a beacon in space (like wormhole effects): */
const withBeacon = calculate({ ...fit, incoming: beacon(beaconTypeId) });
/* What EVE would not let you fly, in `violations` of the calculation: */
const validated = calculate(fit, { validate: true });

/* To write a fit back out, as EFT, an ESI fitting, esf/1 text, an esf/1 link or binary esf/1 (a Uint8Array, the most compact way to store a fit): */
const eft = save_eft(fit);
const toEsi = save_esi_fitting(fit);
const esf = save_esf(fit);
const link = "esf1:" + save_esf_link(fit);
const binary = save_esf_binary(fit);
```

Every result has its attributes by ID, in a `Map`; [sde.eveship.fit](https://sde.eveship.fit/) lists the ID, name, unit and meaning of each.
For example, the EHP and DPS of the fit, and the DPS of each weapon:

```js
/* Attribute IDs, as listed on https://sde.eveship.fit/. */
const EHP = -43; /* ehp */
const DPS = -12; /* damagePerSecondWithoutReload */

const ehp = calculation.ship.attributes.get(EHP).value;
/* A fit without weapons or drones has no DPS at all. */
const dps = calculation.ship.attributes.get(DPS)?.value ?? 0;
console.log(`${ehp.toFixed(0)} EHP, ${dps.toFixed(1)} DPS`);

/* The results of the items are in the order of the items of the fit. */
fit.items.forEach((item, index) => {
  const itemDps = calculation.items[index].attributes.get(DPS);
  if (itemDps !== undefined) console.log(`type ${item.type_id}: ${itemDps.value.toFixed(1)} DPS`);
});
```

The main repository explains [what Dogma is](https://github.com/EVEShipFit/dogma-engine#what-dogma-is), [which attributes are on the ship, an item, its charge or the character](https://github.com/EVEShipFit/dogma-engine#reading-a-calculation), and [what every field of a fit and a calculation means](https://github.com/EVEShipFit/dogma-engine#input-and-output).

`load_sde` may only be called once.

An EFT import matches the English names in `sde.dat`.
To also match the other languages EVE supports, hand `names.dat` (also in `@eveshipfit/sde`) to `load_names` the same way, after `load_sde`.

Bad input, like a fit that does not read or names a type the SDE does not know, throws an `Error` named `DogmaError`.
Its `code` tells what is wrong, and the fields next to it what it is about; the `DogmaError` type lists them all:

```js
try {
  const imported = import_fit(text);
} catch (error) {
  if (error.name !== "DogmaError") throw error;
  if (error.code === "UNKNOWN_TYPE") console.log(`unknown item: ${error.type_name}`);
  else console.log(`not a fit: ${error.message}`);
}
```

A call made the wrong way, like one before `load_sde`, throws a plain `Error`.

Fits and calculations are plain objects, described by the included TypeScript types.

### Advanced

`import_fit` works out the format itself. When you know which format you have, or have an ESI fitting or killmail already parsed as an object, each format has a function of its own.
These leave the states as the format stores them (none, but for esf/1); `post_load` sets the ones an in-game import gives.

```js
import {
  load_eft,
  load_esi_fitting,
  load_dna,
  load_esi_killmail,
  load_esf,
  load_esf_link,
  load_esf_binary,
  load_link,
  post_load,
} from "@eveshipfit/dogma-engine";

/* A fit built by hand: */
const fit = {
  ship: { type_id: 587 },
  items: [{ type_id: 2873, slot: { type: "high", index: 0 }, state: "active", charge: { type_id: 185 } }],
  character: { skills: { 3300: 5 } },
};
/* EFT, the text format EVE copies a fit to the clipboard in: */
const fromEft = load_eft("[Rifter, My Rifter]\n200mm AutoCannon I");
/* A fitting a character saved in game, as ESI returns it: */
const fromEsi = load_esi_fitting(fitting);
/* DNA, the fits EVE links to in chat, with or without its `fitting:` prefix: */
const fromDna = load_dna(dna);
/* A killmail, as ESI returns it, for the fit of the ship that died: */
const fromKillmail = load_esi_killmail(killmail);
/* esf/1, as text, as a link (without its `esf1:` prefix) or in its binary form: */
const fromEsf = load_esf("%esf/1\nRifter\n200mm AutoCannon I\n");
const fromEsfLink = load_esf_link(link);
const fromEsfBinary = load_esf_binary(binary);
/* An older EVEShip.fit link, `<version>:<payload>`, with the payload gunzipped and unbase64'd: */
const fromLink = load_link(version, payload);

/* Set the states an in-game import gives (set the skills first): */
const settled = post_load({ ...fromEsi, character: { skills } });
```

## More

How the engine works, the attributes EVEShip.fit adds and the fitting rules it validates are all in the [main repository](https://github.com/EVEShipFit/dogma-engine).
