package fit.eveship.dogma

import java.io.IOException
import java.nio.file.Files
import java.nio.file.Path
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNamingStrategy

/**
 * Calculates the dogma attributes of an EVE Online ship fit.
 *
 * Load `sde.dat` once with [loadSde], then calculate as many fits as you like.
 * Every call is thread-safe.
 */
object DogmaEngine {
    /** What [load] returns, or null when the input is bad. */
    private inline fun <T> orNull(load: () -> T): T? =
        try {
            load()
        } catch (_: DogmaException) {
            null
        }

    @OptIn(ExperimentalSerializationApi::class)
    private val json = Json {
        namingStrategy = JsonNamingStrategy.SnakeCase
        explicitNulls = false
        encodeDefaults = true
    }

    /**
     * Load `sde.dat`; returns its build number. Only once per process.
     *
     * @throws IllegalStateException if the SDE is already loaded.
     * @throws DogmaException.Data if the bytes are not an SDE.
     * @throws DogmaException.SdeTooOld if the SDE is older than this engine reads.
     */
    fun loadSde(bytes: ByteArray): Int = Native.loadSde(bytes)

    /**
     * Load `sde.dat` from disk; returns its build number. Only once per process.
     *
     * @throws IllegalStateException if the SDE is already loaded.
     * @throws DogmaException.Data if the bytes are not an SDE.
     * @throws DogmaException.SdeTooOld if the SDE is older than this engine reads.
     * @throws IOException if the file cannot be read.
     */
    fun loadSde(path: Path): Int = loadSde(Files.readAllBytes(path))

    /**
     * Load `names.dat`, so imports also match names in other languages than English. Only once per process.
     *
     * @throws IllegalStateException if the SDE is not loaded, or the names already are.
     * @throws DogmaException.Data if the bytes are not a names file.
     * @throws DogmaException.BuildMismatch if the names are of another build than the SDE.
     */
    fun loadNames(bytes: ByteArray): Int = Native.loadNames(bytes)

    /**
     * Load `names.dat` from disk; returns its build number. Only once per process.
     *
     * @throws IllegalStateException if the SDE is not loaded, or the names already are.
     * @throws DogmaException.Data if the bytes are not a names file.
     * @throws DogmaException.BuildMismatch if the names are of another build than the SDE.
     * @throws IOException if the file cannot be read.
     */
    fun loadNames(path: Path): Int = loadNames(Files.readAllBytes(path))

    /**
     * Import a fit from text in any format [FitFormat] lists, as a user pastes it, flown by [character].
     *
     * A format that does not store module states, all but esf/1, gets the ones an in-game import gives; how many
     * drones are launched depends on the skills of [character].
     *
     * When you know which format you have, each one has a `load` function of its own; follow it with [postLoad] for the
     * states.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws DogmaException if the text is in none of the formats ([DogmaException.MalformedFit]), or is not a fit
     *   this can read in the format it is in; the message starts with that format.
     */
    fun importFit(text: String, character: Character = Character()): ImportedFit =
        json.decodeFromString(Native.importFit(text, json.encodeToString(character)))

    /**
     * Like [importFit], but null when the text is in none of the formats, or is not a fit this can read in the format it
     * is in.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     */
    fun importFitOrNull(text: String, character: Character = Character()): ImportedFit? =
        orNull { importFit(text, character) }

    /**
     * Load a fit from EFT, the text format EVE copies a fit to the clipboard in.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws DogmaException if the text is not an EFT this can read: it is empty or its first line is not
     *   `[<ship>, <name>]` ([DogmaException.MalformedFit]), a name matches no type ([DogmaException.UnknownType]), a
     *   module fits no slot ([DogmaException.NoSlot]), or a mutation is malformed ([DogmaException.Mutation]) or does not
     *   apply to its item ([DogmaException.NotMutable]).
     */
    fun loadEft(eft: String): Fit = json.decodeFromString(Native.loadEft(eft))

    /**
     * Like [loadEft], but null when the text is not an EFT this can read.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     */
    fun loadEftOrNull(eft: String): Fit? = orNull { loadEft(eft) }

    /**
     * Write a fit as EFT, in English.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws DogmaException.UnknownType if the fit names a type the SDE does not know.
     * @throws IllegalArgumentException if a number in the fit is outside what the engine takes, like a negative
     *   quantity or a slot index above 255 (65535 for a booster).
     */
    fun saveEft(fit: Fit): String = Native.saveEft(json.encodeToString(fit))

    /**
     * Load a fit from an ESI fitting, the fits a character saves in game.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws IllegalArgumentException if a quantity is negative.
     */
    fun loadEsiFitting(fitting: EsiFitting): Fit =
        json.decodeFromString(Native.loadEsiFitting(json.encodeToString(fitting)))

    /**
     * Write a fit as an ESI fitting.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws IllegalArgumentException if a number in the fit is outside what the engine takes, like a negative
     *   quantity or a slot index above 255 (65535 for a booster).
     */
    fun saveEsiFitting(fit: Fit): EsiFitting =
        json.decodeFromString(Native.saveEsiFitting(json.encodeToString(fit)))

    /**
     * Set the module, drone and fighter states the fit would get when imported in-game, as EFT, ESI and DNA don't store them.
     * Set the skills in [Fit.character] first.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws IllegalArgumentException if a number in the fit is outside what the engine takes, like a negative
     *   quantity or a slot index above 255 (65535 for a booster).
     */
    fun postLoad(fit: Fit): Fit = json.decodeFromString(Native.postLoad(json.encodeToString(fit)))

    /**
     * Load the fit of the ship that died from a killmail, as ESI returns it.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws IllegalArgumentException if a quantity is negative.
     */
    fun loadEsiKillmail(killmail: EsiKillmail): Fit =
        json.decodeFromString(Native.loadEsiKillmail(json.encodeToString(killmail)))

    /**
     * Load a fit from DNA, the fits EVE links to in chat.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws DogmaException if the DNA has no ship or a type or quantity is not a number
     *   ([DogmaException.MalformedFit]), its ship is not a ship, structure, container or deployable
     *   ([DogmaException.NotAHull]), or a type is unknown ([DogmaException.UnknownType]).
     */
    fun loadDna(dna: String): Fit = json.decodeFromString(Native.loadDna(dna))

    /**
     * Like [loadDna], but null when the DNA is not a fit this can read.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     */
    fun loadDnaOrNull(dna: String): Fit? = orNull { loadDna(dna) }

    /**
     * Load a fit from an EVEShip.fit link, given its version and its payload once unbase64'd and gunzipped.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws DogmaException if the version is not one ever written ([DogmaException.UnknownLinkVersion]), or is
     *   `killmail` ([DogmaException.KillmailLink]), or the payload is not a fit of that version.
     */
    fun loadLink(version: String, payload: String): Fit =
        json.decodeFromString(Native.loadLink(version, payload))

    /**
     * Like [loadLink], but null when the link is not a fit this can read.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     */
    fun loadLinkOrNull(version: String, payload: String): Fit? = orNull { loadLink(version, payload) }

    /**
     * Load a fit from an esf/1 document, as text.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws DogmaException if the document is not valid esf/1 ([DogmaException.MalformedFit], or
     *   [DogmaException.UnknownType] for a type the SDE does not know), no fit in it stands on its own
     *   ([DogmaException.FitRule]), or that fit is not of a ship, structure, container or deployable
     *   ([DogmaException.NotAHull]), or has a mutaplasmid that does not apply to its item
     *   ([DogmaException.NotMutable]).
     */
    fun loadEsf(text: String): Fit = json.decodeFromString(Native.loadEsf(text))

    /**
     * Like [loadEsf], but null when the document is not a fit this can read.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     */
    fun loadEsfOrNull(text: String): Fit? = orNull { loadEsf(text) }

    /**
     * Load a fit from an esf/1 link: the binary form, in base64url.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws DogmaException if the link is not base64url or not valid esf/1 ([DogmaException.MalformedFit], or
     *   [DogmaException.UnknownType] for a type the SDE does not know), no fit in it stands on its own
     *   ([DogmaException.FitRule]), or that fit is not of a ship, structure, container or deployable
     *   ([DogmaException.NotAHull]), or has a mutaplasmid that does not apply to its item
     *   ([DogmaException.NotMutable]).
     */
    fun loadEsfLink(link: String): Fit = json.decodeFromString(Native.loadEsfLink(link))

    /**
     * Like [loadEsfLink], but null when the link is not a fit this can read.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     */
    fun loadEsfLinkOrNull(link: String): Fit? = orNull { loadEsfLink(link) }

    /**
     * Load a fit from an esf/1 document, in its binary form.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws DogmaException if the data is not valid esf/1 ([DogmaException.MalformedFit], or
     *   [DogmaException.UnknownType] for a type the SDE does not know), no fit in it stands on its own
     *   ([DogmaException.FitRule]), or that fit is not of a ship, structure, container or deployable
     *   ([DogmaException.NotAHull]), or has a mutaplasmid that does not apply to its item
     *   ([DogmaException.NotMutable]).
     */
    fun loadEsfBinary(data: ByteArray): Fit = json.decodeFromString(Native.loadEsfBinary(data))

    /**
     * Like [loadEsfBinary], but null when the data is not a fit this can read.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     */
    fun loadEsfBinaryOrNull(data: ByteArray): Fit? = orNull { loadEsfBinary(data) }

    /**
     * Write a fit as an esf/1 document, as text.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws DogmaException.UnknownType if the fit names a type the SDE does not know.
     * @throws IllegalArgumentException if a number in the fit is outside what the engine takes, like a negative
     *   quantity or a slot index above 255 (65535 for a booster).
     */
    fun saveEsf(fit: Fit): String = Native.saveEsf(json.encodeToString(fit))

    /**
     * Write a fit as an esf/1 link: the binary form, in base64url.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws DogmaException.UnknownType if the fit names a type the SDE does not know.
     * @throws IllegalArgumentException if a number in the fit is outside what the engine takes, like a negative
     *   quantity or a slot index above 255 (65535 for a booster).
     */
    fun saveEsfLink(fit: Fit): String = Native.saveEsfLink(json.encodeToString(fit))

    /**
     * Write a fit as an esf/1 document, in its binary form: the most compact way to store a fit.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws DogmaException.UnknownType if the fit names a type the SDE does not know.
     * @throws IllegalArgumentException if a number in the fit is outside what the engine takes, like a negative
     *   quantity or a slot index above 255 (65535 for a booster).
     */
    fun saveEsfBinary(fit: Fit): ByteArray = Native.saveEsfBinary(json.encodeToString(fit))

    /**
     * Calculate every attribute of the ship, its items and the character.
     *
     * @throws IllegalStateException if the SDE is not loaded.
     * @throws IllegalArgumentException if a number in the fit is outside what the engine takes, like a negative
     *   quantity or a slot index above 255 (65535 for a booster).
     */
    fun calculate(fit: Fit, options: Options = Options()): Calculation =
        json.decodeFromString(Native.calculate(json.encodeToString(fit), json.encodeToString(options)))

    /**
     * What a beacon in space hands to every fit in there with it; put it in [Fit.incoming].
     *
     * @throws IllegalStateException if the SDE is not loaded.
     */
    fun beacon(typeId: Int): Projection = json.decodeFromString(Native.beacon(typeId))
}
