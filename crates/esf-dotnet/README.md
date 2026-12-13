# EVEShip.fit's Dogma Engine for .NET

This library calculates accurately statistics of an EVE Online ship fit.

The input are several data-files provided by EVE Online, together with a ship fit.
The output are all the Dogma attributes of the ship, its items and the character.

The engine is written in Rust; this package wraps it for .NET 8 and up, so every lookup happens inside Rust.
The package carries the native library for Linux and macOS on x64 and arm64, and Windows on x64.

## Install

```bash
dotnet add package EveShipFit.DogmaEngine
```

## Usage

`sde.dat` and `names.dat` come from [`@eveshipfit/sde`](https://www.npmjs.com/package/@eveshipfit/sde).

```csharp
using EveShipFit.Dogma;

var buildNumber = DogmaEngine.LoadSde("sde.dat");

// A fit as a user pastes it: EFT, DNA, esf/1 (as text or as an `esf1:` link), an ESI fitting or an ESI killmail.
// It gets the module states an in-game import gives, which depend on the skills of the character.
var imported = DogmaEngine.ImportFit(text, new Character { Skills = new Dictionary<int, int> { [3300] = 5 } });
var fit = imported.Fit; // And imported.Format tells which format it was.

var calculation = DogmaEngine.Calculate(fit);
// Or if you want to know the source of the effects:
var withSources = DogmaEngine.Calculate(fit, new Options(Sources: true));
// Or if you have a beacon in space (like wormhole effects):
var withBeacon = DogmaEngine.Calculate(fit with { Incoming = DogmaEngine.Beacon(beaconTypeId) });
// What EVE would not let you fly, in `Violations` of the calculation:
var validated = DogmaEngine.Calculate(fit, new Options(Validate: true));

// To write a fit back out, as EFT, an ESI fitting, esf/1 text, an esf/1 link or binary esf/1 (a byte[], the most compact way to store a fit):
var eft = DogmaEngine.SaveEft(fit);
var toEsi = DogmaEngine.SaveEsiFitting(fit);
var esf = DogmaEngine.SaveEsf(fit);
var esfLink = "esf1:" + DogmaEngine.SaveEsfLink(fit);
var esfBinary = DogmaEngine.SaveEsfBinary(fit);
```

Every result has its attributes by ID; [sde.eveship.fit](https://sde.eveship.fit/) lists the ID, name, unit and meaning of each.
For example, the EHP and DPS of the fit, and the DPS of each weapon:

```csharp
// Attribute IDs, as listed on https://sde.eveship.fit/.
const int Ehp = -43; // ehp
const int Dps = -12; // damagePerSecondWithoutReload

var ehp = calculation.Ship.Attributes[Ehp].Value;
// A fit without weapons or drones has no DPS at all.
var dps = calculation.Ship.Attributes.TryGetValue(Dps, out var shipDps) ? shipDps.Value : 0.0;
Console.WriteLine($"{ehp:F0} EHP, {dps:F1} DPS");

// The results of the items are in the order of the items of the fit.
foreach (var (item, result) in fit.Items.Zip(calculation.Items))
{
    if (result.Attributes.TryGetValue(Dps, out var itemDps))
        Console.WriteLine($"type {item.TypeId}: {itemDps.Value:F1} DPS");
}
```

The main repository explains [what Dogma is](https://github.com/EVEShipFit/dogma-engine#what-dogma-is), [which attributes are on the ship, an item, its charge or the character](https://github.com/EVEShipFit/dogma-engine#reading-a-calculation), and [what every field of a fit and a calculation means](https://github.com/EVEShipFit/dogma-engine#input-and-output).

`LoadSde` may only be called once per process.

An EFT import matches the English names in `sde.dat`.
To also match the other languages EVE supports, load `names.dat` as well:

```csharp
DogmaEngine.LoadNames("names.dat");
```

Bad input, like a fit that does not read or names a type the SDE does not know, throws a `DogmaException` (an `ArgumentException`):
`MalformedFitException` (with `Line`) when it is not a fit in its format, `UnknownTypeException` (with `Name` or `TypeId`) for a type the SDE does not know, `InvalidFitException` when the fit reads but cannot be used, and `SdeException` for a bad `sde.dat` or `names.dat`.

```csharp
try
{
    var imported = DogmaEngine.ImportFit(text);
}
catch (UnknownTypeException e)
{
    Console.WriteLine($"unknown item: {e.Name}");
}
catch (DogmaException e)
{
    Console.WriteLine($"not a fit: {e.Message}");
}
```

A call made the wrong way still throws a plain `ArgumentException` (a number the engine does not take) or `InvalidOperationException` (calling before `LoadSde`).
Every call is thread-safe, so a thread pool calculates fits in parallel.

The types are records, but as in any C# record, a list or dictionary in one compares by reference, not by its contents.


### Advanced

`ImportFit` works out the format itself. When you know which format you have, or have an ESI fitting or killmail already parsed as an object, each format has a method of its own.
These leave the states as the format stores them (none, but for esf/1); `PostLoad` sets the ones an in-game import gives.

```csharp
// A fit built by hand:
var fit = new Fit
{
    Ship = new Ship(587),
    Items = [new FitItem(2873, new Slot.High(0), State.Active, Charge: new Charge(185))],
    Character = new Character { Skills = new Dictionary<int, int> { [3300] = 5 } },
};
// EFT, the text format EVE copies a fit to the clipboard in:
var fromEft = DogmaEngine.LoadEft("[Rifter, My Rifter]\n200mm AutoCannon I");
// A fitting a character saved in game, as ESI returns it:
var fromEsi = DogmaEngine.LoadEsiFitting(fitting);
// DNA, the fits EVE links to in chat, with or without its `fitting:` prefix:
var fromDna = DogmaEngine.LoadDna(dna);
// A killmail, as ESI returns it, for the fit of the ship that died:
var fromKillmail = DogmaEngine.LoadEsiKillmail(killmail);
// esf/1, as text, as a link (without its `esf1:` prefix) or in its binary form:
var fromEsf = DogmaEngine.LoadEsf("%esf/1\nRifter\n200mm AutoCannon I\n");
var fromEsfLink = DogmaEngine.LoadEsfLink(link);
var fromEsfBinary = DogmaEngine.LoadEsfBinary(esfBinary);
// An older EVEShip.fit link, `<version>:<payload>`, with the payload gunzipped and unbase64'd:
var fromLink = DogmaEngine.LoadLink(version, payload);

// Set the states an in-game import gives (set the skills first):
var settled = DogmaEngine.PostLoad(fromEsi with { Character = new Character { Skills = skills } });
```

## Building

You need Rust and the [.NET SDK](https://dotnet.microsoft.com/download).
The build compiles the Rust library for your platform first:

```bash
dotnet test crates/esf-dotnet/tests
```

The tests read the data-files from `node_modules`; run `npm ci` in the root first, or point `ESF_SDE` and `ESF_NAMES` at them.
