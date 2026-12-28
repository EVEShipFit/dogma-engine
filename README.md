# EVEShip.fit's Dogma Engine

[![crates.io](https://img.shields.io/crates/v/esf-dogma-engine.svg)](https://crates.io/crates/esf-dogma-engine)
[![npm](https://img.shields.io/npm/v/%40eveshipfit%2Fdogma-engine.svg)](https://www.npmjs.com/package/@eveshipfit/dogma-engine)
[![PyPI](https://img.shields.io/pypi/v/eveshipfit-dogma-engine.svg)](https://pypi.org/project/eveshipfit-dogma-engine/)
[![Maven Central](https://img.shields.io/maven-central/v/fit.eveship/dogma-engine.svg)](https://central.sonatype.com/artifact/fit.eveship/dogma-engine)
[![NuGet](https://img.shields.io/nuget/v/EveShipFit.DogmaEngine.svg)](https://www.nuget.org/packages/EveShipFit.DogmaEngine)
[![CI](https://github.com/EVEShipFit/dogma-engine/actions/workflows/testing.yml/badge.svg)](https://github.com/EVEShipFit/dogma-engine/actions/workflows/testing.yml)
[![docs.rs](https://img.shields.io/docsrs/esf-dogma-engine)](https://docs.rs/esf-dogma-engine)

[![Discord](https://img.shields.io/badge/Discord-Join-5865F2?logo=discord&logoColor=white)](https://discord.gg/S5V5BkvNf7)

This library calculates accurately statistics of an EVE Online ship fit.

The input are several data-files provided by EVE Online, together with a ship fit.
The output are all the Dogma attributes of the ship, its items and the character.

## What Dogma is

Dogma is the rules system EVE Online uses for the numbers of ships, and of everything fitted to them or flying them.
Every ship, module, charge, drone, skill and implant has _attributes_, numbered values like the `maxVelocity` (37) of a ship, the `cpu` (50) a module uses, or the `emDamage` (114) of a charge.
The SDE, the data EVE publishes, gives the base value of each.

What changes those values are _effects_, which every type has too.
An effect holds modifiers, like "add this attribute of mine to the `maxVelocity` of the ship", or "multiply the rate of fire of every small projectile turret by this".
That is how a skill boosts a module, a module boosts the ship, and the bonuses of a hull boost its weapons.
Some modifiers are stacking penalised, so a third damage module adds less than the first.

The engine starts from the base values, applies every effect of the fit the way EVE does, and returns the result:
the numbers EVE shows in the fitting window and in the "show info" of the ship and its modules.

Dogma knows nothing about effective hitpoints, damage per second or whether the capacitor is stable; EVE works those out in its user interface.
This engine works those out as well, and returns them as attributes of their own.
They have a negative ID, to keep them apart from the attributes of EVE, and like those, their IDs do not change.

Every attribute, those of EVE and those this engine adds, is listed with its ID, name, unit and meaning on [sde.eveship.fit](https://sde.eveship.fit/).

## Reading a calculation

A calculation has a result for every part of the fit, and every result has its attributes by ID: the `base` value from the SDE, and the `value` after all effects.
Which attribute is on which result follows EVE:

- `ship`: the hull, with everything about the ship as a whole.
  Hitpoints and resistances, speed and agility, signature radius, targeting, capacitor, and the fitting resources it has (`cpuOutput`) and has left (`cpuFree`).
  The totals of the fit are here too, like `ehp`, `damagePerSecondWithoutReload` of all weapons and drones together, `alignTime` and `capacitorStablePercentage`.
- `items`: one result per item of the fit, in the same order.
  A module has what it does and what it costs: the rate of fire (`speed`) of a gun, the `armorDamageAmount` of an armor repairer, the `cpu` it uses.
  A weapon or drone also has its own `damagePerSecondWithoutReload` and `damageVolley`.
  Drones, fighters, implants, boosters and cargo are items too.
  - `charge`: the charge loaded in the module, like ammunition with its damage per damage type.
- `mode`: the tactical mode, for a ship that has one.
- `character`: the pilot, with what skills give outside of the ship, like how many drones the pilot can launch (`maxActiveDrones`) and from how far they can be controlled (`droneControlDistance`).

A result only has the attributes of its type, plus those this engine adds that apply to it, so an attribute can be absent.
Values are in the unit the SDE stores them in, which is not always the one EVE shows:
a resistance is stored as how much damage gets through (`0.36` is a resistance of 64%), and a rate of fire in milliseconds.
[sde.eveship.fit](https://sde.eveship.fit/) gives the unit of each attribute.
For the attributes this engine adds, only `value` means something.

For example, a Rifter with every skill at V and its drones launched:

```text
[Rifter, Example]
Damage Control I
200mm Steel Plates I

1MN Afterburner I

200mm AutoCannon I, Republic Fleet EMP S
200mm AutoCannon I, Republic Fleet EMP S

Hobgoblin I x2
```

calculates to this (cut down to a few attributes, and rounded):

```jsonc
{
  "ship": {
    "attributes": {
      "37": { "base": 365.0, "value": 1048.36 },  // maxVelocity, in m/s
      "267": { "base": 0.4, "value": 0.36 },      // armorEmDamageResonance: 64% resistance
      "-1": { "base": 1.39, "value": 4.98 },      // alignTime, in seconds
      "-12": { "base": 0.0, "value": 97.89 },     // damagePerSecondWithoutReload, of the whole fit
      "-43": { "base": 0.0, "value": 3623.46 }    // ehp
    }
  },
  "items": [
    { "attributes": { /* Damage Control I */ } },
    { "attributes": { /* 200mm Steel Plates I */ } },
    { "attributes": { /* 1MN Afterburner I */ } },
    {
      "attributes": {
        "50": { "base": 9.0, "value": 6.75 },     // cpu it uses
        "51": { "base": 3750.0, "value": 1687.5 }, // speed: rate of fire, in milliseconds
        "-12": { "base": 0.0, "value": 33.94 },   // damagePerSecondWithoutReload, of this gun
        "-21": { "base": 0.0, "value": 57.28 }    // damageVolley, of this gun
      },
      "charge": {
        "attributes": {
          "114": { "base": 10.35, "value": 10.35 } // emDamage, per shot before the damage modifier of the gun
        }
      }
    }
    // ... the other gun and the drones
  ]
}
```

So the EHP of the fit is `ship.attributes[-43].value`, and the DPS of the first gun, the fourth item, `items[3].attributes[-12].value`.
Look up the IDs you need on [sde.eveship.fit](https://sde.eveship.fit/) and keep them as constants in your code; how that looks in each language is under [Usage](#usage).

## Input and output

`calculate` takes a fit and options, and returns a calculation.
All identifiers are those from the SDE; [sde.eveship.fit](https://sde.eveship.fit/) lists every attribute.
What a calculation looks like, and what the attributes on each part of it are, is explained under [Reading a calculation](#reading-a-calculation).

### Fit

- `name` (optional): name of the fit.
- `ship`: the ship being fitted.
  - `type_id`: its type.
  - `mode` (optional): type ID of the active mode, for ships that have modes.
    _Whether the mode belongs to the ship is not checked._
- `items`: everything fitted or carried. Each item has:
  - `type_id`: its type.
  - `slot`: where the item is.
    - `type`: `high`, `medium`, `low`, `rig`, `subsystem`, `service`, `fighter_tube`, `fighter_bay`, `implant`, `booster`, `drone_bay` or `cargo`.
    - `index`: position within that slot type, starting at 0 (`implant` and `booster` starting at 1).
      Absent for `fighter_bay`, `drone_bay` and `cargo`.
  - `quantity` (optional, default 1): stack size for drones, fighters and cargo. For fighters in a tube, the squadron size.
  - `state`: requested state; `offline`, `online`, `active` or `overload`.
  - `charge` (optional): the loaded charge, as `type_id`.
  - `mutation` (optional): for mutated items (Abyssal modules, mutated drones, ...).
    - `base`: type ID of the item before it was mutated.
    - `attributes`: the rolled value per attribute ID.
  - `fighter_abilities` (optional): the abilities a fighter uses, as effect IDs. Absent means the fighter's default abilities.
  - `booster_side_effects` (optional): the side effects a booster rolled, as effect IDs. Absent means none.
  - `spool` (optional): for modules whose bonus grows every cycle, how far it has spooled.
    Only per-second stats use it; volley is always unspooled. Absent means fully spooled.
    - `multiplier_bonus`: the bonus reached so far; 0.0 is unspooled, 2.125 is +212.5%.
- `character` (optional):
  - `skills`: level (0 to 5) per skill type ID. A missing skill gives no bonuses.
  - `security_status` (optional, default 0.0): the pilot's security status, -10.0 to 5.0.
- `environment` (optional): where the fit is.
  - `damage_profile` (optional, default 0.25 each): incoming damage for effective hitpoints, as `em`, `explosive`, `kinetic` and `thermal` (relative to each other).
  - `security` (optional, default `high_sec`): `high_sec`, `low_sec`, `null_sec` or `wormhole`.
  - `reactive_hardener` (optional, default `do_not_adapt`): what a Reactive Armor or Shield Hardener shifts its resistances towards.
    `do_not_adapt` leaves them where EVE shows them, `damage_profile` shifts towards `damage_profile`, and
    `{"profile": {..}}` shifts towards a profile of its own, written the same way as `damage_profile`.
- `incoming` (optional): what effects and buffs to apply that come from outside the ship.
  A calculation reports the same shape as `outgoing`: feed one fit's result into another's `incoming` links them up.
  - `buffs` (optional, default none): buffs to apply, like the ones a command burst hands out.
    - `id`: which buff, as `dbuffCollections` in the SDE numbers them.
    - `value`: how strong it is, in whatever the buff's operation reads.
  - `effects` (optional, default none): effects aimed at the fit, like a stasis webifier.
    - `type_id`: the type the effect belongs to; its category decides the stacking penalty.
    - `effect_id`: which effect, as `dogmaEffects` in the SDE numbers them.
    - `attributes`: the value per attribute ID the effect reads, worked out by the fit that aimed it.
    - `quantity` (optional, default 1): how many items aim it, like the size of a drone stack.

### Options

- `sources` (optional, default false): report per attribute what its value was calculated from.
  Leave it off unless you show it; it makes the calculation several times bigger.
- `validate` (optional, default false): also report the fitting rules the fit breaks, as `violations`.

### Calculation

- `ship`: result for the ship.
- `mode`: result for the mode; absent when the fit has no mode.
- `items`: one result per item of the fit, in the same order.
- `character`: result for the character.
- `buffs`: the buffs that landed, ordered by id. Those of `incoming`, plus the ones the fit's own bursts hand out: a fleet boost reaches the ship running it. What is missing lost to another source of the same buff, or the SDE has no such buff.
  - `id`: which buff, as `dbuffCollections` in the SDE numbers them.
  - `value`: how strong it is, in whatever the buff's operation reads.
- `outgoing`: what the fit hands to other fits, in the shape `incoming` takes.
- `violations`: the fitting rules the fit breaks; only with the `validate` option.
  Absent means they were not looked for, an empty list means none were broken.

Each result has:

- `attributes`: per attribute ID, its `base` value before effects and its final `value`.
  An attribute with a negative ID is one this engine adds; its `base` means nothing.
  With the `sources` option, also `sources`: every modifier on it, in the order they were applied. Each has:
  - `from`: where it comes from; `type` is `ship`, `mode`, `character`, `item` or `charge` (with the `index` into `items`), `projected` (with the `index` into `incoming.effects`), `skill` (with its `type_id`) or `buff` (with its `id`).
  - `effect_id`: the effect that holds the modifier; `null` for a buff, which has none.
  - `source_attribute_id`: the attribute on the source that holds `value`; `null` for a buff, which carries its own strength.
  - `operator`: `pre_assign`, `pre_mul`, `pre_div`, `mod_add`, `mod_sub`, `post_mul`, `post_div`, `post_percent` or `post_assign`.
  - `value`: the value of the modifying attribute, or the strength of the buff.
  - `quantity`: how many times it counts. A stacking penalised stack is listed once per counted item, plus once for the rest.
  - `penalty`: the stacking penalty factor it got, or `null` if not penalised. Only the eight strongest bonuses and the eight strongest maluses count; the rest get 0.
  - `applied`: false when the source's state is too low for the effect.

  How much each source added is not reported: multiplications compound and stacking penalties depend on order, so there is no single answer.
- `state`: the state the item reached, which can be lower than requested.
- `max_state`: the highest state the item can reach.
- `charge`: result for its charge, if it has one.

## Validation

The `validate` option checks if the fit violates any rules that would prevent you from flying it in-game.
The calculation then carries `violations`, grouped by the kind of rule and, within a kind, in the order of `items`.
An empty list means the fit breaks no rules; absent means the option was off.

Every rule reads the values after skills and modules changed them, so validation is part of `calculate()`
rather than a call of its own; asking for both costs one calculation, not two.

Each violation has:

- `target`: what the rule is about.
  - `ship`, for what the ship carries as a whole.
  - `item`, with the `index` into `items`.
  - `charge`, with the `index` into `items` of the item holding it.
- `rule`: the rule, and the values that failed it. `type` says which:
  - `resource`: `resource` ran out, `used` of `available`.
    One of `cpu`, `powergrid`, `calibration`, `drone_bay`, `drone_bandwidth`, `launched_drones`, `fighter_bay`, `fighter_tubes`, `light_fighter_tubes`, `support_fighter_tubes`, `heavy_fighter_tubes`, `cargo_bay` or `charge_capacity`.
  - `slots`: more items in the `slot` rack than the ship has, `used` of `available`.
    One of `high`, `medium`, `low`, `rig`, `subsystem`, `service`, `turret` or `launcher`; the last two are hardpoints a weapon takes on top of its slot.
  - `wrong_slot`: the item belongs in the `expected` rack.
  - `not_a_module`: something other than a module in a high, medium, low, rig, subsystem or service slot.
  - `not_a_drone`: something other than a drone in the drone bay.
  - `not_a_fighter`: something other than a fighter in a fighter tube or the fighter bay.
  - `not_an_implant`: something other than an implant or booster in an implant or booster slot.
  - `slot_taken`: another item of the fit is in this slot too.
  - `wrong_slot_index`: an implant or booster outside the slot it occupies, which is `expected`.
  - `subsystem_taken`: another subsystem covers the same part of the ship.
  - `no_pilot`: an implant or booster on a structure, container or deployable, which no pilot flies; it does nothing there.
  - `skill`: the character is missing `type_id`, or has it at `level` where the item asks for `required`.
  - `rig_size`: a rig of size `item` where the `ship` takes another.
  - `ship_restricted`: the item cannot go on this ship at all.
  - `capital_item`: a capital item on a ship that is not a capital.
  - `structure_item`: a structure module or fighter on a hull that is not a structure.
  - `ship_item`: a module or fighter of a ship on a structure.
  - `max_group`: `used` of `group_id` are `limit` (`fitted`, `online` or `active`), where `allowed` may be.
    This is what keeps a second propulsion module from running: an afterburner and a microwarpdrive share a group.
  - `max_type`: `used` of `type_id` are fitted, where `allowed` may be.
  - `active_while_cloaked`: a module is active while a cloaking device is active.
  - `cannot_cloak`: a cloaking device is active on a ship that cannot cloak.
  - `not_a_hull`: the ship is not a ship, structure, container or deployable; it is the only violation reported then.
  - `not_a_mode`: the `mode` is not a tactical mode.
  - `not_a_skill`: `type_id` among the skills is not a skill.
  - `charge_group`: a charge of a group the module does not take.
  - `charge_size`: a charge of size `charge` where the `module` takes another.

## Usage

The engine is published for Rust, Javascript, Python, Kotlin and .NET, and all five give the same results.
In each, you load `sde.dat` once, and then calculate as many fits as you like.

A fit as a user pastes it is imported with `import_fit` (`importFit` in Kotlin, `ImportFit` in .NET).
It works out the format, and gives the fit the module states an in-game import gives, which depend on the skills of the character.
It reads:

- EFT, the text format EVE copies a fit to the clipboard in. It matches the English names in `sde.dat`; also load `names.dat` to match the other languages EVE supports.
- DNA, the fits EVE links to in chat, with or without its `fitting:` prefix.
- esf/1, as text starting with `%esf/`, or as a link: `esf1:` followed by binary esf/1 in base64url.
- ESI fitting, as JSON.
- ESI killmail, as JSON.

Every format also has functions of its own, to read only that format and to save a fit back to most of them:

- EFT: load and save.
- esf/1: load and save, as text, as a link, and in its binary form (the most compact way to store a fit).
- ESI fitting: load and save.
- ESI killmail: load only.
- DNA: load only.
- EVEShip.fit link of the versions before esf/1: load only.

These leave the states as the format stores them (none, but for esf/1); `post_load` sets the ones an in-game import gives.

How each package is built is explained under [Integration](#integration).

### Rust

The crate is published on crates.io as [`esf-dogma-engine`](https://crates.io/crates/esf-dogma-engine).
`esf-data` reads `sde.dat`, and `esf-format` loads and saves the formats above.

```bash
cargo add esf-dogma-engine esf-data
```

```rust
use esf_data::Sde;
use esf_dogma_engine::{Fit, Options, beacon, calculate};

let sde = Sde::new(std::fs::read("sde.dat")?)?;

let fit: Fit = serde_json::from_str(
    r#"{
        "ship": {"type_id": 587},
        "items": [
            {
                "type_id": 2873,
                "slot": {"type": "high", "index": 0},
                "state": "active",
                "charge": {"type_id": 185}
            }
        ],
        "character": {"skills": {"3300": 5}}
    }"#,
)?;

let calculation = calculate(&sde, &fit, &Options::default());
// Or if you want to know the source of the effects:
let with_sources = calculate(&sde, &fit, &Options { sources: true, ..Default::default() });
// Or if you have a beacon in space (like wormhole effects):
let with_beacon = calculate(&sde, &Fit { incoming: beacon(&sde, beacon_type_id), ..fit }, &Options::default());

// What EVE would not let you fly, in `violations` of the calculation:
let validated = calculate(&sde, &fit, &Options { validate: true, ..Default::default() });
```

A fit as a user pastes it is imported with `esf-format` (`cargo add esf-format`):

```rust
use esf_data::InfoNameSde;
use esf_dogma_engine::Character;
use esf_format::import_fit;

let names = InfoNameSde::new(&sde, None)?;
let imported = import_fit(&sde, &names, text, Character::default())?;
let calculation = calculate(&sde, &imported.fit, &Options::default());
```

Every result has its attributes by ID; [sde.eveship.fit](https://sde.eveship.fit/) lists the ID, name, unit and meaning of each.
For example, the EHP and DPS of the fit, and the DPS of each weapon:

```rust
// Attribute IDs, as listed on https://sde.eveship.fit/.
const EHP: i32 = -43; // ehp
const DPS: i32 = -12; // damagePerSecondWithoutReload

let ehp = calculation.ship.attributes[&EHP].value;
// A fit without weapons or drones has no DPS at all.
let dps = calculation.ship.attributes.get(&DPS).map_or(0.0, |attribute| attribute.value);
println!("{ehp:.0} EHP, {dps:.1} DPS");

// The results of the items are in the order of the items of the fit.
for (item, result) in imported.fit.items.iter().zip(&calculation.items) {
    if let Some(dps) = result.attributes.get(&DPS) {
        println!("type {}: {:.1} DPS", item.type_id, dps.value);
    }
}
```

### Javascript (WebAssembly)

The WebAssembly variant is published on npm as
[`@eveshipfit/dogma-engine`](https://www.npmjs.com/package/@eveshipfit/dogma-engine).
How to use it is explained in [its README](./crates/esf-wasm/README.md).

### Python

The Python variant is published on PyPI as
[`eveshipfit-dogma-engine`](https://pypi.org/project/eveshipfit-dogma-engine/).
How to use it is explained in [its README](./crates/esf-python/README.md).

### Kotlin

The Kotlin variant runs on the JVM, and is published on Maven Central as
[`fit.eveship:dogma-engine`](https://central.sonatype.com/artifact/fit.eveship/dogma-engine).
How to use it is explained in [its README](./crates/esf-kotlin/README.md).

### .NET

The .NET variant is published on NuGet as
[`EveShipFit.DogmaEngine`](https://www.nuget.org/packages/EveShipFit.DogmaEngine).
How to use it is explained in [its README](./crates/esf-dotnet/README.md).

### MCP

An MCP server, so AI assistants can calculate fits.
How to use it is explained in [its README](./crates/esf-mcp/README.md).

## Development

Make sure you have [Rust installed](https://www.rust-lang.org/tools/install).

Next, we need the data-files.
They are Flatbuffers, built by [sde-patched](https://github.com/EVEShipFit/sde-patched) and published on npm as [`@eveshipfit/sde`](https://www.npmjs.com/package/@eveshipfit/sde):

```bash
npm ci
```

- `sde.dat` holds everything needed to calculate a fit.
  Its major version must be at least `MIN_SDE_VERSION`; an older one is refused on load.
- `names.dat` holds the type names in the other seven languages EVE supports.
  It is optional.

English names live in `sde.dat`, so an EFT-fit written in English imports without it; `names.dat` is only consulted when a name does not match.

After that, we can run the application.

```bash
flatc --rust --gen-onefile -o crates/esf-data/src/sde/ node_modules/@eveshipfit/sde/specs/eve.fbs node_modules/@eveshipfit/sde/specs/names.fbs
cargo run --release -p esf-cli
```

For example, some attributes of a fit with every skill at L0 except two:

```bash
printf '[Nergal, Spool]\nLight Entropic Disintegrator II, Occult S\n' \
  | cargo run --release -p esf-cli -- -l 0 --skill "Gunnery=4" --skill "Rapid Firing=2" -a damage -a speed
```

It prints a table on a terminal and JSON otherwise; see `--help` for the rest.

Or to write the fit back out as EFT, instead of calculating it:

```bash
printf '[Nergal, Spool]\nLight Entropic Disintegrator II, Occult S\n' \
  | cargo run --release -p esf-cli -- --eft
```

The input can also be an [esf/1](https://github.com/EVEShipFit/esf-format) document, text or binary.
`--esf check`, `--esf canonical` and `--esf binary` check one, or write it in canonical form.
That is the interface the esf/1 test suite runs against:

```bash
uv run --project ../esf-format/tools esf-test -- target/release/esf-cli --esf
```

The regression suite reads the same paths; set `ESF_SDE` and `ESF_NAMES` to point it elsewhere.

## How it works

The engine calculates a fit in four passes:

- [pass 1](./crates/esf-dogma-engine/src/calculate/pass_1.rs): collect all the Dogma attributes of the hull and modules.
- [pass 2](./crates/esf-dogma-engine/src/calculate/pass_2.rs): collect all the Dogma effects of the hull and modules.
- [pass 3](./crates/esf-dogma-engine/src/calculate/pass_3.rs): apply all the Dogma effects to the hull/modules, calculating the actual Dogma attribute values.
- [pass 4](./crates/esf-dogma-engine/src/calculate/pass_4.rs): add the attributes EVE works out in its user interface rather than in Dogma, like EHP and DPS, as attributes with a negative ID.
  Which of those exist is defined in [EVEShipFit/sde-patched](https://github.com/EVEShipFit/sde-patched).

## Regression

The engine is locked down by snapshot tests.
A case calculates one fit with one set of skills, and compares the result against a stored snapshot in [tests/snapshots](./tests/snapshots).

```bash
cargo test
```

If failures are expected differences, use `insta` to resolve them:

```bash
cargo install cargo-insta
cargo insta review
```

## Fuzzing

[fuzz](./fuzz) has a target per input format (`dna`, `eft`, `esf`, `esi`, `killmail`, `link`), `import` for all of them at once, `fit_json` for a `Fit` as JSON, and `fit` for the `Fit` struct itself.
Each loads its input, calculates it, and writes it back out; a panic, or an input taking over 10 seconds, is a finding.
So is a NaN or infinite value, except in `fit_json`: it takes any number, and a silly number gives NaN or infinity by right.
Every run seeds the corpus with every fit of the regression tests.

```bash
cargo install cargo-fuzz
fuzz/manage.py             # every target, spread over all CPUs
fuzz/run.sh eft 600 4      # one target: seconds, jobs
```

`manage.py` stops a target after 60 minutes without new corpus (`--quiet`), and gives its CPUs to the others.
Findings land in `fuzz/artifacts/<target>/`, logs in `fuzz/logs/`.

## Integration

Every variant is built from the same Rust crates; the `flatc` step from [Development](#development) comes first.

### Rust

The engine itself is a plain crate; [`esf-cli`](./crates/esf-cli) is an example of using it.

```bash
cargo build --release -p esf-dogma-engine
```

### Javascript (WebAssembly)

The primary goal of this library is to build a WebAssembly variant that can easily be used in the browser.
This means that there is no need for a server-component, and everything can be calculated in the browser.

This is done with [wasm-pack](https://rustwasm.github.io/wasm-pack/):

```bash
cargo install wasm-pack
wasm-pack build crates/esf-wasm --release --target web --out-dir ../../pkg
```

In the `pkg` folder is now a NPM module to use.

### Python

This is done with [maturin](https://www.maturin.rs/):

```bash
cargo install maturin
maturin build --release
```

In the `target/wheels` folder is now a wheel to install.

### Kotlin

This is done with [Gradle](https://gradle.org/), which builds the Rust library for your platform first:

```bash
gradle -p crates/esf-kotlin test jar
```

In the `crates/esf-kotlin/build/libs` folder is now a JAR to use.

### .NET

This is done with the [.NET SDK](https://dotnet.microsoft.com/download), which builds the Rust library for your platform first:

```bash
dotnet test crates/esf-dotnet/tests
dotnet pack crates/esf-dotnet/dotnet
```

In the `crates/esf-dotnet/dotnet/bin/Release` folder is now a NuGet package to use.
