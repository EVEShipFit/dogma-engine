using System.Text.Json;

namespace EveShipFit.Dogma;

/// <summary>
/// The input is bad: a fit, link or data file the engine cannot use.
/// </summary>
/// <remarks>
/// Catch this to handle what a user hands you; a call made the wrong way still throws a plain
/// <see cref="ArgumentException"/> or <see cref="InvalidOperationException"/>. It extends
/// <see cref="ArgumentException"/>, which every bad input threw before.
/// </remarks>
public abstract class DogmaException : ArgumentException
{
    private protected DogmaException(string message) : base(message)
    {
    }

    /// <summary>The exception for a failure, as the native library describes it in JSON.</summary>
    internal static DogmaException FromNative(string json)
    {
        using var document = JsonDocument.Parse(json);
        var failure = document.RootElement;
        var message = failure.GetProperty("message").GetString() ?? "";

        int? Number(string name) =>
            failure.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.Number ? value.GetInt32() : null;
        string? Text(string name) =>
            failure.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null;

        return failure.GetProperty("kind").GetString() switch
        {
            "malformed_fit" or "unknown_link_version" or "killmail_link" => new MalformedFitException(message, Number("line")),
            "unknown_type" => new UnknownTypeException(message, Text("name"), Number("type_id")),
            "data" or "build_mismatch" or "sde_too_old" => new SdeException(message),
            _ => new InvalidFitException(message),
        };
    }
}

/// <summary>
/// The input is not a fit in the format it should be in, like an EFT without its header, an EVEShip.fit link of a
/// version never written, or a link to a killmail.
/// </summary>
public sealed class MalformedFitException : DogmaException
{
    /// <summary>Make one.</summary>
    public MalformedFitException(string message, int? line = null) : base(message)
    {
        Line = line;
    }

    /// <summary>The line that is wrong, counting from 1, when it is known.</summary>
    public int? Line { get; }
}

/// <summary>
/// A type the SDE does not know, by <see cref="Name"/> or by <see cref="TypeId"/>.
/// </summary>
public sealed class UnknownTypeException : DogmaException
{
    /// <summary>Make one.</summary>
    public UnknownTypeException(string message, string? name = null, int? typeId = null) : base(message)
    {
        Name = name;
        TypeId = typeId;
    }

    /// <summary>The name of the type, when the input named it.</summary>
    public string? Name { get; }

    /// <summary>The id of the type, when the input gave one.</summary>
    public int? TypeId { get; }
}

/// <summary>
/// The fit reads, but is not one the engine can use: a module fits no slot, a mutation is malformed or does not apply
/// to its item, the fit is not of a ship, structure, container or deployable, a rack has more than 256 slots, or it
/// breaks another rule a fit has to keep.
/// </summary>
public sealed class InvalidFitException : DogmaException
{
    /// <summary>Make one.</summary>
    public InvalidFitException(string message) : base(message)
    {
    }
}

/// <summary>
/// <c>sde.dat</c> or <c>names.dat</c> is not one, the SDE is older than this engine reads, or the two are of
/// different builds.
/// </summary>
public sealed class SdeException : DogmaException
{
    /// <summary>Make one.</summary>
    public SdeException(string message) : base(message)
    {
    }
}
