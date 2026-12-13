"""What the engine raises when the input is bad.

Every error here is a `DogmaError`, which is a `ValueError`, as every bad input
raised before. Catch `DogmaError` to handle what a user hands you; a call made
the wrong way, like a fit whose numbers do not fit the engine, still raises a
plain `ValueError`, and a call before `load_sde` a `RuntimeError`.
"""

from functools import partial
from typing import Any


class DogmaError(ValueError):
    """The input is bad: a fit, link or data file the engine cannot use."""

    def __reduce__(self) -> tuple[Any, ...]:
        # Pickle the fields as well, so an error raised in a worker process arrives whole.
        return (partial(type(self), **self.__dict__), self.args)


class MalformedFitError(DogmaError):
    """The input is not a fit in the format it should be in.

    `line` is the line that is wrong, counting from 1, when it is known.
    """

    def __init__(self, message: str, line: int | None = None) -> None:
        super().__init__(message)
        self.line = line


class UnknownLinkVersionError(MalformedFitError):
    """An EVEShip.fit link of a `version` that was never written."""

    def __init__(self, message: str, version: str) -> None:
        super().__init__(message)
        self.version = version


class KillmailLinkError(MalformedFitError):
    """An EVEShip.fit link to a killmail, which holds no fit; load the killmail from ESI instead."""


class UnknownTypeError(DogmaError):
    """A type the SDE does not know, by `name` or by `type_id`.

    Either is `None` when the input did not give it.
    """

    def __init__(self, message: str, name: str | None = None, type_id: int | None = None) -> None:
        super().__init__(message)
        self.name = name
        self.type_id = type_id


class NoSlotError(DogmaError):
    """A type, by `name`, that fits in no slot."""

    def __init__(self, message: str, name: str) -> None:
        super().__init__(message)
        self.name = name


class MutationError(DogmaError):
    """A mutation that is malformed."""


class NotMutableError(MutationError):
    """A `mutaplasmid` that cannot mutate its `item`, both by name."""

    def __init__(self, message: str, item: str, mutaplasmid: str) -> None:
        super().__init__(message)
        self.item = item
        self.mutaplasmid = mutaplasmid


class NotAHullError(DogmaError):
    """The fit is not of a ship, structure, container or deployable.

    `type_id` is what it is of, when it is known.
    """

    def __init__(self, message: str, type_id: int | None = None) -> None:
        super().__init__(message)
        self.type_id = type_id


class TooManySlotsError(DogmaError):
    """A `rack`, like `"high"`, with more than 256 slots."""

    def __init__(self, message: str, rack: str) -> None:
        super().__init__(message)
        self.rack = rack


class FitRuleError(DogmaError):
    """The fit reads, but breaks a rule a fit has to keep."""


class DataError(DogmaError):
    """`sde.dat` or `names.dat` is not one."""


class BuildMismatchError(DataError):
    """`sde.dat` and `names.dat` are of different builds: `sde` and `names`."""

    def __init__(self, message: str, sde: int, names: int) -> None:
        super().__init__(message)
        self.sde = sde
        self.names = names


class SdeTooOldError(DataError):
    """`sde.dat` is of major version `found`, but this engine reads `needed` or newer."""

    def __init__(self, message: str, found: int, needed: int) -> None:
        super().__init__(message)
        self.found = found
        self.needed = needed


_KINDS: dict[str, type[DogmaError]] = {
    "malformed_fit": MalformedFitError,
    "unknown_link_version": UnknownLinkVersionError,
    "killmail_link": KillmailLinkError,
    "unknown_type": UnknownTypeError,
    "no_slot": NoSlotError,
    "mutation": MutationError,
    "not_mutable": NotMutableError,
    "not_a_hull": NotAHullError,
    "too_many_slots": TooManySlotsError,
    "fit_rule": FitRuleError,
    "data": DataError,
    "build_mismatch": BuildMismatchError,
    "sde_too_old": SdeTooOldError,
}


def _from_native(failure: dict[str, Any]) -> DogmaError:
    """The error for a failure, as the native library describes it."""
    fields = dict(failure)
    kind = _KINDS.get(fields.pop("kind"), FitRuleError)
    message = fields.pop("message")
    return kind(message, **fields)
