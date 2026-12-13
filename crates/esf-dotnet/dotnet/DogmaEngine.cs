using System.Text.Json;
using System.Text.Json.Serialization;

namespace EveShipFit.Dogma;

/// <summary>
/// Calculates the dogma attributes of an EVE Online ship fit.
/// Load <c>sde.dat</c> once with <see cref="LoadSde(string)"/>, then calculate as many fits as you like.
/// Every call is thread-safe.
/// </summary>
public static class DogmaEngine
{
    private static readonly JsonSerializerOptions Json = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        Converters = { new JsonStringEnumConverter(JsonNamingPolicy.SnakeCaseLower) },
    };

    private static string Encode<T>(T value) => JsonSerializer.Serialize(value, Json);

    private static T Decode<T>(string json) => JsonSerializer.Deserialize<T>(json, Json)!;

    /// <summary>Load <c>sde.dat</c>; returns its build number. Only once per process.</summary>
    /// <exception cref="InvalidOperationException">The SDE is already loaded.</exception>
    /// <exception cref="SdeException">The bytes are not an SDE, or one older than this engine reads.</exception>
    public static int LoadSde(ReadOnlySpan<byte> bytes) => Native.LoadSde(bytes);

    /// <summary>Load <c>sde.dat</c> from disk; returns its build number. Only once per process.</summary>
    /// <exception cref="InvalidOperationException">The SDE is already loaded.</exception>
    /// <exception cref="SdeException">The bytes are not an SDE, or one older than this engine reads.</exception>
    /// <exception cref="IOException">The file cannot be read.</exception>
    /// <exception cref="UnauthorizedAccessException">The file may not be read.</exception>
    public static int LoadSde(string path) => LoadSde(File.ReadAllBytes(path));

    /// <summary>Load <c>names.dat</c>, so imports also match names in other languages than English. Only once per process.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded, or the names already are.</exception>
    /// <exception cref="SdeException">The bytes are not a names file, or are of another build than the
    /// SDE.</exception>
    public static int LoadNames(ReadOnlySpan<byte> bytes) => Native.LoadNames(bytes);

    /// <summary>Load <c>names.dat</c> from disk; returns its build number. Only once per process.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded, or the names already are.</exception>
    /// <exception cref="SdeException">The bytes are not a names file, or are of another build than the
    /// SDE.</exception>
    /// <exception cref="IOException">The file cannot be read.</exception>
    /// <exception cref="UnauthorizedAccessException">The file may not be read.</exception>
    public static int LoadNames(string path) => LoadNames(File.ReadAllBytes(path));

    /// <summary>
    /// Import a fit from text in any format <see cref="FitFormat"/> lists, as a user pastes it, flown by
    /// <paramref name="character"/>. A format that does not store module states, all but esf/1, gets the ones an in-game
    /// import gives; how many drones are launched depends on the skills of the character.
    /// </summary>
    /// <remarks>
    /// When you know which format you have, each one has a <c>Load</c> method of its own; follow it with
    /// <see cref="PostLoad"/> for the states.
    /// </remarks>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="DogmaException">The text is in none of the formats (<see cref="MalformedFitException"/>), or is
    /// not a fit this can read in the format it is in; the message starts with that format.</exception>
    public static ImportedFit ImportFit(string text, Character? character = null) =>
        Decode<ImportedFit>(Native.ImportFit(text, Encode(character ?? new Character())));

    /// <summary>Load a fit from EFT, the text format EVE copies a fit to the clipboard in.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="MalformedFitException">The text is empty, or its first line is not
    /// <c>[&lt;ship&gt;, &lt;name&gt;]</c>.</exception>
    /// <exception cref="UnknownTypeException">A name matches no type.</exception>
    /// <exception cref="InvalidFitException">A module fits no slot, or a mutation is malformed or does not apply to its
    /// item.</exception>
    public static Fit LoadEft(string eft) => Decode<Fit>(Native.LoadEft(eft));

    /// <summary>Write a fit as EFT, in English.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="UnknownTypeException">The fit names a type the SDE does not know.</exception>
    /// <exception cref="ArgumentException">A number in the fit is outside what the engine takes, like a negative
    /// quantity or a slot index above 255 (65535 for a booster).</exception>
    public static string SaveEft(Fit fit) => Native.SaveEft(Encode(fit));

    /// <summary>Load a fit from an ESI fitting, the fits a character saves in game.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="ArgumentException">A quantity is negative.</exception>
    public static Fit LoadEsiFitting(EsiFitting fitting) => Decode<Fit>(Native.LoadEsiFitting(Encode(fitting)));

    /// <summary>Write a fit as an ESI fitting.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="ArgumentException">A number in the fit is outside what the engine takes, like a negative
    /// quantity or a slot index above 255 (65535 for a booster).</exception>
    public static EsiFitting SaveEsiFitting(Fit fit) => Decode<EsiFitting>(Native.SaveEsiFitting(Encode(fit)));

    /// <summary>
    /// Set the module, drone and fighter states the fit would get when imported in-game, as EFT, ESI and DNA don't store them.
    /// Set the skills in <see cref="Fit.Character"/> first.
    /// </summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="ArgumentException">A number in the fit is outside what the engine takes, like a negative
    /// quantity or a slot index above 255 (65535 for a booster).</exception>
    public static Fit PostLoad(Fit fit) => Decode<Fit>(Native.PostLoad(Encode(fit)));

    /// <summary>Load the fit of the ship that died from a killmail, as ESI returns it.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="ArgumentException">A quantity is negative.</exception>
    public static Fit LoadEsiKillmail(EsiKillmail killmail) => Decode<Fit>(Native.LoadEsiKillmail(Encode(killmail)));

    /// <summary>Load a fit from DNA, the fits EVE links to in chat.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="MalformedFitException">The DNA has no ship, or a type or quantity is not a number.</exception>
    /// <exception cref="InvalidFitException">Its ship is not a ship, structure, container or deployable.</exception>
    /// <exception cref="UnknownTypeException">A type is unknown.</exception>
    public static Fit LoadDna(string dna) => Decode<Fit>(Native.LoadDna(dna));

    /// <summary>Load a fit from an EVEShip.fit link, given its version and its payload once unbase64'd and gunzipped.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="MalformedFitException">The version is not one ever written, or is <c>killmail</c> (which holds
    /// no fit).</exception>
    /// <exception cref="DogmaException">The payload is not a fit of that version.</exception>
    public static Fit LoadLink(string version, string payload) => Decode<Fit>(Native.LoadLink(version, payload));

    /// <summary>Load a fit from an esf/1 document, as text.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="MalformedFitException">The document is not valid esf/1.</exception>
    /// <exception cref="UnknownTypeException">The document names a type the SDE does not know.</exception>
    /// <exception cref="InvalidFitException">No fit in it stands on its own, or that fit breaks a rule of esf/1, is not
    /// of a ship, structure, container or deployable, or has a mutaplasmid that does not apply to its item.</exception>
    public static Fit LoadEsf(string text) => Decode<Fit>(Native.LoadEsf(text));

    /// <summary>Load a fit from an esf/1 link: the binary form, in base64url.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="MalformedFitException">The link is not base64url or not valid esf/1.</exception>
    /// <exception cref="UnknownTypeException">The link names a type the SDE does not know.</exception>
    /// <exception cref="InvalidFitException">No fit in it stands on its own, or that fit breaks a rule of esf/1, is not
    /// of a ship, structure, container or deployable, or has a mutaplasmid that does not apply to its item.</exception>
    public static Fit LoadEsfLink(string link) => Decode<Fit>(Native.LoadEsfLink(link));

    /// <summary>Load a fit from an esf/1 document, in its binary form.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="MalformedFitException">The data is not valid esf/1.</exception>
    /// <exception cref="UnknownTypeException">The data names a type the SDE does not know.</exception>
    /// <exception cref="InvalidFitException">No fit in it stands on its own, or that fit breaks a rule of esf/1, is not
    /// of a ship, structure, container or deployable, or has a mutaplasmid that does not apply to its item.</exception>
    public static Fit LoadEsfBinary(ReadOnlySpan<byte> data) => Decode<Fit>(Native.LoadEsfBinary(data));

    /// <summary>Write a fit as an esf/1 document, as text.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="UnknownTypeException">The fit names a type the SDE does not know.</exception>
    /// <exception cref="ArgumentException">A number in the fit is outside what the engine takes, like a negative
    /// quantity or a slot index above 255 (65535 for a booster).</exception>
    public static string SaveEsf(Fit fit) => Native.SaveEsf(Encode(fit));

    /// <summary>Write a fit as an esf/1 link: the binary form, in base64url.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="UnknownTypeException">The fit names a type the SDE does not know.</exception>
    /// <exception cref="ArgumentException">A number in the fit is outside what the engine takes, like a negative
    /// quantity or a slot index above 255 (65535 for a booster).</exception>
    public static string SaveEsfLink(Fit fit) => Native.SaveEsfLink(Encode(fit));

    /// <summary>Write a fit as an esf/1 document, in its binary form: the most compact way to store a fit.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="UnknownTypeException">The fit names a type the SDE does not know.</exception>
    /// <exception cref="ArgumentException">A number in the fit is outside what the engine takes, like a negative
    /// quantity or a slot index above 255 (65535 for a booster).</exception>
    public static byte[] SaveEsfBinary(Fit fit) => Native.SaveEsfBinary(Encode(fit));

    /// <summary>Calculate every attribute of the ship, its items and the character.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    /// <exception cref="ArgumentException">A number in the fit is outside what the engine takes, like a negative
    /// quantity or a slot index above 255 (65535 for a booster).</exception>
    public static Calculation Calculate(Fit fit, Options? options = null) =>
        Decode<Calculation>(Native.Calculate(Encode(fit), Encode(options ?? new Options())));

    /// <summary>What a beacon in space hands to every fit in there with it; put it in <see cref="Fit.Incoming"/>.</summary>
    /// <exception cref="InvalidOperationException">The SDE is not loaded.</exception>
    public static Projection Beacon(int typeId) => Decode<Projection>(Native.Beacon(typeId));
}
