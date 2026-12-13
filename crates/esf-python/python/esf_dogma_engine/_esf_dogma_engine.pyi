from .types import (
    Calculation,
    Character,
    EsiFitting,
    EsiKillmail,
    Fit,
    ImportedFit,
    Options,
    Projection,
)

def load_sde(bytes: bytes) -> int:
    """Load `sde.dat`. Returns the SDE build number.

    Has to be called before `calculate`; calling it twice raises.

    Raises:
        RuntimeError: the SDE was already loaded.
        DataError: the bytes are not an SDE.
        SdeTooOldError: the SDE is older than this engine reads.
    """

def load_names(bytes: bytes) -> int:
    """Load `names.dat`. Returns its build number.

    Optional: without it `load_eft` only matches English names. The SDE has to
    be loaded first, and calling it twice raises.

    Raises:
        RuntimeError: the SDE is not loaded, or the names already were.
        DataError: the bytes are not a names file.
        BuildMismatchError: the names are of another build than the SDE.
    """

def import_fit(text: str, character: Character | None = None) -> ImportedFit:
    """Import a fit from text in any format `FitFormat` lists, as a user
    pastes it, flown by `character`.

    Returns the fit and the format it was in. A format that does not store
    module states, all but esf/1, gets the ones an in-game import gives; how
    many drones are launched depends on the skills of `character`.

    When you know which format you have, each one has a `load_*` function of
    its own; follow it with `post_load` for the states.

    Raises:
        RuntimeError: the SDE is not loaded.
        ValueError: the character does not describe what it should.
        DogmaError: the text is in none of the formats (`MalformedFitError`),
            or is not a fit this can read in the format it is in; the message
            starts with that format.
    """

def load_eft(eft: str) -> Fit:
    """Load a fit from EFT, the text format EVE copies a fit to the clipboard in.

    The fit has no skills; fill in `character` yourself.

    Raises:
        RuntimeError: the SDE is not loaded.
        MalformedFitError: the text is empty, or its first line is not
            `[<ship>, <name>]`.
        UnknownTypeError: a name matches no type.
        NoSlotError: a module fits no slot.
        MutationError: a mutation is malformed, or does not apply to its item
            (`NotMutableError`).
    """

def save_eft(fit: Fit) -> str:
    """Write a fit as EFT, the text format EVE copies a fit to the clipboard in.

    Raises:
        RuntimeError: the SDE is not loaded.
        ValueError: the fit does not describe what it should.
        UnknownTypeError: the fit names a type the SDE does not know.
    """

def load_esi_fitting(fitting: EsiFitting) -> Fit:
    """Load a fit from an ESI fitting, the fits a character saves in game.

    The fit has no skills; fill in `character` yourself. A charge in the slot
    of a module is loaded in it; items under a flag a fit has no place for are
    left out.

    Raises:
        RuntimeError: the SDE is not loaded.
        ValueError: the fitting does not describe what it should.
    """

def save_esi_fitting(fit: Fit) -> EsiFitting:
    """Write a fit as an ESI fitting, the fits a character saves in game.

    ESI has no fighter tubes, implants or boosters: a squadron goes in the
    fighter bay, the others in the cargo. States are not kept.

    Raises:
        RuntimeError: the SDE is not loaded.
        ValueError: the fit does not describe what it should.
    """

def post_load(fit: Fit) -> Fit:
    """Set the module, drone and fighter states the fit would get when
    imported in-game, as EFT, ESI and DNA don't store them.

    Set the character's skills first.

    Raises:
        RuntimeError: the SDE is not loaded.
        ValueError: the fit does not describe what it should.
    """

def load_esi_killmail(killmail: EsiKillmail) -> Fit:
    """Load the fit of the ship that died from a killmail, as ESI returns it.

    The fit has no skills, and is named after the killmail. A charge in the
    slot of a module is loaded in it; what was destroyed and what dropped are
    added up. Items under a flag a fit has no place for, and what was inside a
    container, are left out.

    Raises:
        RuntimeError: the SDE is not loaded.
        ValueError: the killmail does not describe what it should.
    """

def load_dna(dna: str) -> Fit:
    """Load a fit from DNA, the fits EVE links to in chat, with or without its
    `fitting:` prefix.

    The fit has no skills and no name. A module fills the next free slot of
    its rack; drones and fighters go in their bay, anything else in the cargo.
    A DNA cut short, without its closing `::`, loses its last item.

    Raises:
        RuntimeError: the SDE is not loaded.
        MalformedFitError: the DNA has no ship, or a type or quantity is not a
            number.
        NotAHullError: its ship is not a ship, structure, container or
            deployable.
        UnknownTypeError: a type is unknown.
    """

def load_link(version: str, payload: str) -> Fit:
    """Load a fit from an EVEShip.fit link, of any version before `v4`.

    A link is `<version>:<payload>`; hand over the payload once it is
    base64-decoded and gunzipped. The fit has no skills.

    Raises:
        RuntimeError: the SDE is not loaded.
        UnknownLinkVersionError: the version is not one ever written.
        KillmailLinkError: the version is `killmail`, which holds no fit.
        DogmaError: the payload is not a fit of that version.
    """

def load_esf(text: str) -> Fit:
    """Load a fit from an esf/1 document, as text.

    Of a document with several fits, this is the first one no other fit
    carries. The fit has no skills.

    Raises:
        RuntimeError: the SDE is not loaded.
        MalformedFitError: the document is not valid esf/1.
        UnknownTypeError: the document names a type the SDE does not know.
        FitRuleError: the fit breaks a rule of esf/1, or no fit in the
            document stands on its own.
        NotAHullError: the fit is not of a ship, structure, container or
            deployable.
        NotMutableError: the fit has a mutaplasmid that does not apply to its
            item.
    """

def load_esf_link(link: str) -> Fit:
    """Load a fit from an esf/1 link: the binary form, in base64url.

    Raises:
        RuntimeError: the SDE is not loaded.
        MalformedFitError: the link is not base64url, or not valid esf/1.
        UnknownTypeError: the link names a type the SDE does not know.
        FitRuleError: the fit breaks a rule of esf/1, or no fit in the link
            stands on its own.
        NotAHullError: the fit is not of a ship, structure, container or
            deployable.
        NotMutableError: the fit has a mutaplasmid that does not apply to its
            item.
    """

def load_esf_binary(data: bytes) -> Fit:
    """Load a fit from an esf/1 document, in its binary form.

    Raises:
        RuntimeError: the SDE is not loaded.
        MalformedFitError: the data is not valid esf/1.
        UnknownTypeError: the data names a type the SDE does not know.
        FitRuleError: the fit breaks a rule of esf/1, or no fit in the data
            stands on its own.
        NotAHullError: the fit is not of a ship, structure, container or
            deployable.
        NotMutableError: the fit has a mutaplasmid that does not apply to its
            item.
    """

def save_esf(fit: Fit) -> str:
    """Write a fit as an esf/1 document, as text, in canonical form.

    Raises:
        RuntimeError: the SDE is not loaded.
        ValueError: the fit does not describe what it should.
        UnknownTypeError: the fit names a type the SDE does not know.
    """

def save_esf_link(fit: Fit) -> str:
    """Write a fit as an esf/1 link: the binary form, in base64url.

    Raises:
        RuntimeError: the SDE is not loaded.
        ValueError: the fit does not describe what it should.
        UnknownTypeError: the fit names a type the SDE does not know.
    """

def save_esf_binary(fit: Fit) -> bytes:
    """Write a fit as an esf/1 document, in its binary form: the most compact
    way to store a fit.

    Raises:
        RuntimeError: the SDE is not loaded.
        ValueError: the fit does not describe what it should.
        UnknownTypeError: the fit names a type the SDE does not know.
    """

def calculate(fit: Fit, options: Options | None = None) -> Calculation:
    """Calculate every attribute of the ship, its items and the character.

    Raises:
        RuntimeError: the SDE is not loaded.
        ValueError: the fit or the options do not describe what they should.
    """

def beacon(type_id: int) -> Projection:
    """What a beacon in space hands to every fit in there with it. Put the
    result in `incoming` of a fit to have it applied.

    Raises:
        RuntimeError: the SDE is not loaded.
    """
