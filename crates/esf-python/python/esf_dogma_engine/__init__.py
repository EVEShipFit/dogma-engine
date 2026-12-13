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

An EFT-fit imports into a fit `calculate` reads::

    fit = dogma.load_eft("[Rifter, My Rifter]\n200mm AutoCannon I")

`save_eft` writes one back out, in English::

    eft = dogma.save_eft(fit)

An ESI fitting, as a character saves it in game, goes both ways too::

    fit = dogma.load_esi_fitting(fitting)
    fitting = dogma.save_esi_fitting(fit)

DNA, the fits EVE links to in chat, only loads::

    fit = dogma.load_dna("587:2048;1::")

None carries states; once `character` holds the skills, `post_load` sets
the ones EVE gives an imported fit::

    fit = dogma.post_load(fit)

And a killmail, as ESI returns it, gives the fit of the ship that died::

    fit = dogma.load_esi_killmail(killmail)

An EVEShip.fit link is `<version>:<payload>`, with the payload gzipped and in
base64; unpack it, and hand over both::

    fit = dogma.load_link(version, gzip.decompress(base64.urlsafe_b64decode(payload)).decode())

An esf/1 document, EVEShip.fit's own format, goes both ways as text, and as a
link: its binary form in base64url::

    fit = dogma.load_esf("%esf/1\nRifter\n200mm AutoCannon I\n")
    link = dogma.save_esf_link(fit)

An import matches English names. To also match the other seven languages EVE
supports, load `names.dat` as well::

    from eveshipfit_sde import names_path

    dogma.load_names_from_file(names_path())
"""

import os

from ._esf_dogma_engine import (
    beacon,
    calculate,
    load_dna,
    load_eft,
    load_esf,
    load_esf_link,
    load_esi_fitting,
    load_esi_killmail,
    load_link,
    load_names,
    load_sde,
    post_load,
    save_eft,
    save_esf,
    save_esf_link,
    save_esi_fitting,
)
from .types import (
    Calculation,
    EsiFitting,
    EsiKillmail,
    Fit,
    Options,
    Projection,
    Violation,
)

__all__ = [
    "Calculation",
    "EsiFitting",
    "EsiKillmail",
    "Fit",
    "Options",
    "Projection",
    "Violation",
    "beacon",
    "calculate",
    "load_dna",
    "load_eft",
    "load_esf",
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
