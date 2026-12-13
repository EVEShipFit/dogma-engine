# EVEShip.fit's Dogma Engine for Python

[![PyPI](https://img.shields.io/pypi/v/eveshipfit-dogma-engine.svg)](https://pypi.org/project/eveshipfit-dogma-engine/)
[![Discord](https://img.shields.io/badge/Discord-Join-5865F2?logo=discord&logoColor=white)](https://discord.gg/S5V5BkvNf7)

This library calculates accurately statistics of an EVE Online ship fit.

The input are several data-files provided by EVE Online, together with a ship fit.
The output are all the Dogma attributes of the ship, its items and the character.

The engine is written in Rust; this package wraps it, so every lookup happens inside Rust.

## Install

The `sde` extra brings in [`eveshipfit-sde`](https://pypi.org/project/eveshipfit-sde/), which ships `sde.dat`.

```bash
pip install eveshipfit-dogma-engine[sde]
```

## Usage

```python
import esf_dogma_engine as dogma
from eveshipfit_sde import sde_path

build_number = dogma.load_sde_from_file(sde_path())

# A fit as a user pastes it: EFT, DNA, esf/1 (as text or as an `esf1:` link), an ESI fitting or an ESI killmail.
# It gets the module states an in-game import gives, which depend on the skills of the character.
imported = dogma.import_fit(text, {"skills": {3300: 5}})
fit = imported["fit"]  # And imported["format"] tells which format it was.

calculation = dogma.calculate(fit)
# Or if you want to know the source of the effects:
with_sources = dogma.calculate(fit, {"sources": True})
# Or if you have a beacon in space (like wormhole effects):
with_beacon = dogma.calculate({**fit, "incoming": dogma.beacon(beacon_type_id)})
# What EVE would not let you fly, in `violations` of the calculation:
validated = dogma.calculate(fit, {"validate": True})

# To write a fit back out, as EFT, an ESI fitting, esf/1 text, an esf/1 link or binary esf/1 (bytes, the most compact way to store a fit):
eft = dogma.save_eft(fit)
to_esi = dogma.save_esi_fitting(fit)
esf = dogma.save_esf(fit)
link = "esf1:" + dogma.save_esf_link(fit)
binary = dogma.save_esf_binary(fit)
```

Every result has its attributes by ID; [sde.eveship.fit](https://sde.eveship.fit/) lists the ID, name, unit and meaning of each.
For example, the EHP and DPS of the fit, and the DPS of each weapon:

```python
# Attribute IDs, as listed on https://sde.eveship.fit/.
EHP = -43  # ehp
DPS = -12  # damagePerSecondWithoutReload

ehp = calculation["ship"]["attributes"][EHP]["value"]
# A fit without weapons or drones has no DPS at all.
dps = calculation["ship"]["attributes"].get(DPS, {"value": 0.0})["value"]
print(f"{ehp:.0f} EHP, {dps:.1f} DPS")

# The results of the items are in the order of the items of the fit.
for item, result in zip(fit["items"], calculation["items"]):
    if DPS in result["attributes"]:
        print(f"type {item['type_id']}: {result['attributes'][DPS]['value']:.1f} DPS")
```

The main repository explains [what Dogma is](https://github.com/EVEShipFit/dogma-engine#what-dogma-is), [which attributes are on the ship, an item, its charge or the character](https://github.com/EVEShipFit/dogma-engine#reading-a-calculation), and [what every field of a fit and a calculation means](https://github.com/EVEShipFit/dogma-engine#input-and-output).

`load_sde_from_file` may only be called once per process.

An EFT import matches the English names in `sde.dat`.
To also match the other languages EVE supports, load `names.dat` as well:

```python
from eveshipfit_sde import names_path

dogma.load_names_from_file(names_path())
```

Fits and calculations are plain dicts, typed with `TypedDict` in `esf_dogma_engine.types`.

Bad input, like a fit that does not read or names a type the SDE does not know, raises a `DogmaError` (a `ValueError`).
Its subclasses tell what is wrong, and carry what it is about:

```python
try:
    imported = dogma.import_fit(text)
except dogma.UnknownTypeError as error:
    print(f"unknown item: {error.name}")
except dogma.DogmaError as error:
    print(f"not a fit: {error}")
```

The other subclasses are `MalformedFitError` (with `line`), `UnknownLinkVersionError`, `KillmailLinkError`, `NoSlotError`, `MutationError`, `NotMutableError`, `NotAHullError`, `TooManySlotsError`, `FitRuleError` and `DataError` (with `BuildMismatchError` and `SdeTooOldError`); see `esf_dogma_engine.errors`.
A call made the wrong way still raises a plain `ValueError` (a fit that does not describe what it should) or `RuntimeError` (calling before `load_sde`).

Every function but `load_sde` and `load_names` releases the GIL while it works, so a thread pool calculates fits in parallel.

### Advanced

`import_fit` works out the format itself. When you know which format you have, or have an ESI fitting or killmail already parsed as a dict, each format has a function of its own.
These leave the states as the format stores them (none, but for esf/1); `post_load` sets the ones an in-game import gives.

```python
# A fit built by hand:
fit = {
    "ship": {"type_id": 587},
    "items": [
        {
            "type_id": 2873,
            "slot": {"type": "high", "index": 0},
            "state": "active",
            "charge": {"type_id": 185},
        }
    ],
    "character": {"skills": {3300: 5}},
}
# EFT, the text format EVE copies a fit to the clipboard in:
from_eft = dogma.load_eft("[Rifter, My Rifter]\n200mm AutoCannon I")
# A fitting a character saved in game, as ESI returns it:
from_esi = dogma.load_esi_fitting(fitting)
# DNA, the fits EVE links to in chat, with or without its `fitting:` prefix:
from_dna = dogma.load_dna(dna)
# A killmail, as ESI returns it, for the fit of the ship that died:
from_killmail = dogma.load_esi_killmail(killmail)
# esf/1, as text, as a link (without its `esf1:` prefix) or in its binary form:
from_esf = dogma.load_esf("%esf/1\nRifter\n200mm AutoCannon I\n")
from_esf_link = dogma.load_esf_link(link)
from_esf_binary = dogma.load_esf_binary(binary)
# An older EVEShip.fit link, `<version>:<payload>`, with the payload gunzipped and unbase64'd:
from_link = dogma.load_link(version, payload)

# Set the states an in-game import gives (set the skills first):
settled = dogma.post_load({**from_esi, "character": {"skills": skills}})
```

## More

How the engine works, the attributes EVEShip.fit adds and the fitting rules it validates are all in the [main repository](https://github.com/EVEShipFit/dogma-engine).
