package fit.eveship.dogma

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNamingStrategy

/**
 * The input is bad: a fit, link or data file the engine cannot use.
 *
 * Catch this to handle what a user hands you; a call made the wrong way still throws a plain
 * [IllegalArgumentException] or [IllegalStateException]. Each subclass tells what is wrong, and carries what it is
 * about; [message] says it in words.
 *
 * It extends [IllegalArgumentException], which every bad input threw before.
 */
sealed class DogmaException(message: String) : IllegalArgumentException(message) {
    /** The input is not a fit in the format it should be in. [line] is the line that is wrong, when it is known. */
    open class MalformedFit internal constructor(message: String, val line: Int?) : DogmaException(message)

    /** An EVEShip.fit link of a [version] that was never written. */
    class UnknownLinkVersion internal constructor(message: String, val version: String) : MalformedFit(message, null)

    /** An EVEShip.fit link to a killmail, which holds no fit; load the killmail from ESI instead. */
    class KillmailLink internal constructor(message: String) : MalformedFit(message, null)

    /** A type the SDE does not know, by [name] or by [typeId]; either is null when the input did not give it. */
    class UnknownType internal constructor(message: String, val name: String?, val typeId: Int?) :
        DogmaException(message)

    /** A type, by [name], that fits in no slot. */
    class NoSlot internal constructor(message: String, val name: String) : DogmaException(message)

    /** A mutation that is malformed. */
    open class Mutation internal constructor(message: String) : DogmaException(message)

    /** A [mutaplasmid] that cannot mutate its [item], both by name. */
    class NotMutable internal constructor(message: String, val item: String, val mutaplasmid: String) :
        Mutation(message)

    /** The fit is not of a ship, structure, container or deployable. [typeId] is what it is of, when it is known. */
    class NotAHull internal constructor(message: String, val typeId: Int?) : DogmaException(message)

    /** A [rack], like `high`, with more than 256 slots. */
    class TooManySlots internal constructor(message: String, val rack: String) : DogmaException(message)

    /** The fit reads, but breaks a rule a fit has to keep. */
    class FitRule internal constructor(message: String) : DogmaException(message)

    /** `sde.dat` or `names.dat` is not one. */
    open class Data internal constructor(message: String) : DogmaException(message)

    /** `sde.dat` and `names.dat` are of different builds. */
    class BuildMismatch internal constructor(message: String, val sde: Int, val names: Int) : Data(message)

    /** `sde.dat` is of major version [found], but this engine reads [needed] or newer. */
    class SdeTooOld internal constructor(message: String, val found: Int, val needed: Int) : Data(message)
}

/** A failure as the native library describes it. */
@Serializable
private class NativeFailure(
    val kind: String,
    val message: String,
    val line: Int? = null,
    val version: String? = null,
    val name: String? = null,
    val typeId: Int? = null,
    val item: String? = null,
    val mutaplasmid: String? = null,
    val rack: String? = null,
    val sde: Int? = null,
    val names: Int? = null,
    val found: Int? = null,
    val needed: Int? = null,
)

@OptIn(ExperimentalSerializationApi::class)
private val json = Json {
    namingStrategy = JsonNamingStrategy.SnakeCase
    ignoreUnknownKeys = true
}

/** The exception the native library throws for a failure, given as JSON. */
internal fun dogmaException(failure: String): DogmaException {
    val native = json.decodeFromString<NativeFailure>(failure)
    val message = native.message
    return with(native) {
        when (kind) {
            "malformed_fit" -> DogmaException.MalformedFit(message, line)
            "unknown_link_version" -> DogmaException.UnknownLinkVersion(message, version.orEmpty())
            "killmail_link" -> DogmaException.KillmailLink(message)
            "unknown_type" -> DogmaException.UnknownType(message, name, typeId)
            "no_slot" -> DogmaException.NoSlot(message, name.orEmpty())
            "mutation" -> DogmaException.Mutation(message)
            "not_mutable" -> DogmaException.NotMutable(message, item.orEmpty(), mutaplasmid.orEmpty())
            "not_a_hull" -> DogmaException.NotAHull(message, typeId)
            "too_many_slots" -> DogmaException.TooManySlots(message, rack.orEmpty())
            "data" -> DogmaException.Data(message)
            "build_mismatch" -> DogmaException.BuildMismatch(message, sde ?: 0, names ?: 0)
            "sde_too_old" -> DogmaException.SdeTooOld(message, found ?: 0, needed ?: 0)
            else -> DogmaException.FitRule(message)
        }
    }
}
