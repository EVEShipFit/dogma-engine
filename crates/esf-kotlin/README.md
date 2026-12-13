# EVEShip.fit's Dogma Engine for Kotlin

This library calculates accurately statistics of an EVE Online ship fit.

The input are several data-files provided by EVE Online, together with a ship fit.
The output are all the Dogma attributes of the ship, its items and the character.

The engine is written in Rust; this package wraps it for the JVM, so every lookup happens inside Rust.
The JAR carries the native library for Linux and macOS on x86_64 and aarch64, and Windows on x86_64.

## Install

```kotlin
dependencies {
    implementation("fit.eveship:dogma-engine:<version>")
}
```

## Usage

`sde.dat` and `names.dat` come from [`@eveshipfit/sde`](https://www.npmjs.com/package/@eveshipfit/sde).

```kotlin
import fit.eveship.dogma.*
import java.nio.file.Path

val buildNumber = DogmaEngine.loadSde(Path.of("sde.dat"))

// A fit as a user pastes it: EFT, DNA, esf/1 (as text or as an `esf1:` link), an ESI fitting or an ESI killmail.
// It gets the module states an in-game import gives, which depend on the skills of the character.
val imported = DogmaEngine.importFit(text, Character(skills = mapOf(3300 to 5)))
val fit = imported.fit // And imported.format tells which format it was.

val calculation = DogmaEngine.calculate(fit)
// Or if you want to know the source of the effects:
val withSources = DogmaEngine.calculate(fit, Options(sources = true))
// Or if you have a beacon in space (like wormhole effects):
val withBeacon = DogmaEngine.calculate(fit.copy(incoming = DogmaEngine.beacon(beaconTypeId)))
// What EVE would not let you fly, in `violations` of the calculation:
val validated = DogmaEngine.calculate(fit, Options(validate = true))

// To write a fit back out, as EFT, an ESI fitting, esf/1 text, an esf/1 link or binary esf/1 (a ByteArray, the most compact way to store a fit):
val eft = DogmaEngine.saveEft(fit)
val toEsi = DogmaEngine.saveEsiFitting(fit)
val esf = DogmaEngine.saveEsf(fit)
val link = "esf1:" + DogmaEngine.saveEsfLink(fit)
val binary = DogmaEngine.saveEsfBinary(fit)
```

Every result has its attributes by ID; [sde.eveship.fit](https://sde.eveship.fit/) lists the ID, name, unit and meaning of each.
For example, the EHP and DPS of the fit, and the DPS of each weapon:

```kotlin
// Attribute IDs, as listed on https://sde.eveship.fit/.
const val EHP = -43 // ehp
const val DPS = -12 // damagePerSecondWithoutReload

val ehp = calculation.ship.attributes.getValue(EHP).value
// A fit without weapons or drones has no DPS at all.
val dps = calculation.ship.attributes[DPS]?.value ?: 0.0
println("%.0f EHP, %.1f DPS".format(ehp, dps))

// The results of the items are in the order of the items of the fit.
for ((item, result) in fit.items.zip(calculation.items)) {
    result.attributes[DPS]?.let { println("type ${item.typeId}: %.1f DPS".format(it.value)) }
}
```

The main repository explains [what Dogma is](https://github.com/EVEShipFit/dogma-engine#what-dogma-is), [which attributes are on the ship, an item, its charge or the character](https://github.com/EVEShipFit/dogma-engine#reading-a-calculation), and [what every field of a fit and a calculation means](https://github.com/EVEShipFit/dogma-engine#input-and-output).

`loadSde` may only be called once per process.

An EFT import matches the English names in `sde.dat`.
To also match the other languages EVE supports, load `names.dat` as well:

```kotlin
DogmaEngine.loadNames(Path.of("names.dat"))
```

Bad input, like a fit that does not read or names a type the SDE does not know, throws a `DogmaException` (an `IllegalArgumentException`).
It is sealed; its subclasses tell what is wrong, and carry what it is about:

```kotlin
try {
    val imported = DogmaEngine.importFit(text)
} catch (e: DogmaException) {
    when (e) {
        is DogmaException.UnknownType -> println("unknown item: ${e.name}")
        is DogmaException.MalformedFit -> println("not a fit, at line ${e.line}: ${e.message}")
        else -> println("cannot use this fit: ${e.message}")
    }
}
```

When all you need to know is whether the input is a fit, every function that reads one has an `OrNull` variant, like `toIntOrNull` in the standard library.
It returns null where the other throws a `DogmaException`:

```kotlin
val imported = DogmaEngine.importFitOrNull(text) ?: return showError("not a fit")
```

These are `importFitOrNull`, `loadEftOrNull`, `loadDnaOrNull`, `loadLinkOrNull`, `loadEsfOrNull`, `loadEsfLinkOrNull` and `loadEsfBinaryOrNull`.

A call made the wrong way still throws a plain `IllegalArgumentException` (a number the engine does not take) or `IllegalStateException` (calling before `loadSde`).
Every call is thread-safe, so a thread pool calculates fits in parallel.


### Advanced

`importFit` works out the format itself. When you know which format you have, or have an ESI fitting or killmail already parsed as an object, each format has a function of its own.
These leave the states as the format stores them (none, but for esf/1); `postLoad` sets the ones an in-game import gives.

```kotlin
// A fit built by hand:
val fit = Fit(
    ship = Ship(587),
    items = listOf(
        FitItem(typeId = 2873, slot = Slot.High(0), state = State.ACTIVE, charge = Charge(185)),
    ),
    character = Character(skills = mapOf(3300 to 5)),
)
// EFT, the text format EVE copies a fit to the clipboard in:
val fromEft = DogmaEngine.loadEft("[Rifter, My Rifter]\n200mm AutoCannon I")
// A fitting a character saved in game, as ESI returns it:
val fromEsi = DogmaEngine.loadEsiFitting(fitting)
// DNA, the fits EVE links to in chat, with or without its `fitting:` prefix:
val fromDna = DogmaEngine.loadDna(dna)
// A killmail, as ESI returns it, for the fit of the ship that died:
val fromKillmail = DogmaEngine.loadEsiKillmail(killmail)
// esf/1, as text, as a link (without its `esf1:` prefix) or in its binary form:
val fromEsf = DogmaEngine.loadEsf("%esf/1\nRifter\n200mm AutoCannon I\n")
val fromEsfLink = DogmaEngine.loadEsfLink(link)
val fromEsfBinary = DogmaEngine.loadEsfBinary(binary)
// An older EVEShip.fit link, `<version>:<payload>`, with the payload gunzipped and unbase64'd:
val fromLink = DogmaEngine.loadLink(version, payload)

// Set the states an in-game import gives (set the skills first):
val settled = DogmaEngine.postLoad(fromEsi.copy(character = Character(skills = skills)))
```

## Building

You need Rust and [Gradle](https://gradle.org/).
Gradle builds the Rust library for your platform first:

```bash
gradle -p crates/esf-kotlin test jar
```

The tests read the data-files from `node_modules`; run `npm ci` in the root first, or point `ESF_SDE` and `ESF_NAMES` at them.
