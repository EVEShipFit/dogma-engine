"""Calculates the dogma attributes of an EVE Online ship fit.

Load `sde.dat` once, then calculate as many fits as you like::

    import esf_dogma_engine as dogma

    dogma.load_sde_from_file("sde.dat")
    calculation = dogma.calculate(
        {
            "ship": {"type_id": 587},
            "items": [
                {"type_id": 2873, "slot": {"type": "high", "index": 0}, "state": "active"}
            ],
        }
    )

`pip install eveshipfit-dogma-engine[sde]` brings the data along::

    from eveshipfit_sde import sde_path

    dogma.load_sde_from_file(sde_path())

A fit a user pastes, in whatever format, imports into a fit `calculate`
reads: EFT, DNA, esf/1, an esf/1 link, an ESI fitting or an ESI killmail. It gets
the states EVE gives an imported fit, which depend on the skills::

    imported = dogma.import_fit(text, {"skills": {3300: 5}})
    fit, format = imported["fit"], imported["format"]

`save_eft`, `save_esi_fitting`, `save_esf`, `save_esf_link` and `save_esf_binary` write a fit
back out, in English::

    eft = dogma.save_eft(fit)

When you know which format you have, or have an ESI fitting or killmail
already parsed from JSON, each format has a function of its own. These leave the states as the format
has them (none, but for esf/1); once `character` holds the skills,
`post_load` sets the ones EVE gives an imported fit::

    fit = dogma.post_load(dogma.load_eft("[Rifter, My Rifter]\n200mm AutoCannon I"))
    fit = dogma.post_load(dogma.load_esi_fitting(fitting))
    fit = dogma.post_load(dogma.load_dna("587:2048;1::"))
    fit = dogma.post_load(dogma.load_esi_killmail(killmail))

An EVEShip.fit link is `<version>:<payload>`, with the payload gzipped and in
base64; unpack it, and hand over both::

    fit = dogma.load_link(version, gzip.decompress(base64.urlsafe_b64decode(payload)).decode())

An esf/1 document, EVEShip.fit's own format, goes both ways as text, as a
link (its binary form in base64url), and in its binary form, the most compact
way to store a fit::

    fit = dogma.load_esf("%esf/1\nRifter\n200mm AutoCannon I\n")
    link = dogma.save_esf_link(fit)
    data = dogma.save_esf_binary(fit)

Bad input, like a fit that does not read or names a type the SDE does not
know, raises a `DogmaError`; its subclasses tell what is wrong::

    try:
        fit = dogma.import_fit(text)
    except dogma.UnknownTypeError as error:
        print(f"unknown item: {error.name}")
    except dogma.DogmaError as error:
        print(f"not a fit: {error}")

An import matches English names. To also match the other seven languages EVE
supports, load `names.dat` as well::

    from eveshipfit_sde import names_path

    dogma.load_names_from_file(names_path())
"""

import os

from ._esf_dogma_engine import (
    beacon,
    calculate,
    import_fit,
    load_dna,
    load_eft,
    load_esf,
    load_esf_binary,
    load_esf_link,
    load_esi_fitting,
    load_esi_killmail,
    load_link,
    load_names,
    load_sde,
    post_load,
    save_eft,
    save_esf,
    save_esf_binary,
    save_esf_link,
    save_esi_fitting,
)
from .errors import (
    BuildMismatchError,
    DataError,
    DogmaError,
    FitRuleError,
    KillmailLinkError,
    MalformedFitError,
    MutationError,
    NoSlotError,
    NotAHullError,
    NotMutableError,
    SdeTooOldError,
    TooManySlotsError,
    UnknownLinkVersionError,
    UnknownTypeError,
)
from .types import (
    Calculation,
    EsiFitting,
    EsiKillmail,
    Fit,
    FitFormat,
    ImportedFit,
    Options,
    Projection,
    Violation,
)

__all__ = [
    "BuildMismatchError",
    "Calculation",
    "DataError",
    "DogmaError",
    "EsiFitting",
    "EsiKillmail",
    "Fit",
    "FitFormat",
    "FitRuleError",
    "ImportedFit",
    "KillmailLinkError",
    "MalformedFitError",
    "MutationError",
    "NoSlotError",
    "NotAHullError",
    "NotMutableError",
    "Options",
    "Projection",
    "SdeTooOldError",
    "TooManySlotsError",
    "UnknownLinkVersionError",
    "UnknownTypeError",
    "Violation",
    "beacon",
    "calculate",
    "import_fit",
    "load_dna",
    "load_eft",
    "load_esf",
    "load_esf_binary",
    "load_esf_link",
    "load_esi_fitting",
    "load_esi_killmail",
    "load_link",
    "load_names",
    "load_names_from_file",
    "load_sde",
    "load_sde_from_file",
    "post_load",
    "save_eft",
    "save_esf",
    "save_esf_binary",
    "save_esf_link",
    "save_esi_fitting",
]


def load_sde_from_file(path: str | os.PathLike[str]) -> int:
    """Load `sde.dat` from disk. Returns the SDE build number.

    Like `load_sde`, this may only be called once per process.
    """
    with open(path, "rb") as handle:
        return load_sde(handle.read())


def load_names_from_file(path: str | os.PathLike[str]) -> int:
    """Load `names.dat` from disk. Returns its build number.

    Like `load_names`, this may only be called once per process.
    """
    with open(path, "rb") as handle:
        return load_names(handle.read())
