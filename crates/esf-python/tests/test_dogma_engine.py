import base64
import os
import pickle
import subprocess
import sys
from pathlib import Path

import pytest

import esf_dogma_engine as dogma
from esf_dogma_engine.types import Character, Environment, FitItem

SDE = Path(os.environ.get("ESF_SDE", Path(__file__).parents[3] / "node_modules/@eveshipfit/sde/dist/sde.dat"))
NAMES = Path(os.environ.get("ESF_NAMES", Path(__file__).parents[3] / "node_modules/@eveshipfit/sde/dist/names.dat"))

RIFTER = 587
AUTOCANNON = 2873
AUTOCANNON_200MM = 486
EMP_S = 185
REACTIVE_ARMOR_HARDENER = 4403
GUNNERY = 3300
MINMATAR_FRIGATE = 3329
STRUCTURE_HP = 9
RATE_OF_FIRE = 51
MAX_VELOCITY = 37
ARMOR_KINETIC_RESONANCE = 269


@pytest.fixture(scope="session", autouse=True)
def sde() -> None:
    dogma.load_sde_from_file(SDE)
    dogma.load_names_from_file(NAMES)


def fit(
    *,
    items: list[FitItem] | None = None,
    character: Character | None = None,
    environment: Environment | None = None,
    incoming: dogma.Projection | None = None,
) -> dogma.Fit:
    """A Rifter with one autocannon, plus whatever else is asked for."""
    fit: dogma.Fit = {
        "ship": {"type_id": RIFTER},
        "items": [
            {"type_id": AUTOCANNON, "slot": {"type": "high", "index": 0}, "state": "active"},
            *(items or []),
        ],
    }
    if character is not None:
        fit["character"] = character
    if environment is not None:
        fit["environment"] = environment
    if incoming is not None:
        fit["incoming"] = incoming
    return fit


def test_calculates_a_fit() -> None:
    calculation = dogma.calculate(fit())

    assert calculation["ship"]["attributes"][STRUCTURE_HP]["value"] > 0
    assert calculation["items"][0]["state"] == "active"
    assert len(calculation["items"]) == 1


def test_attribute_keys_are_integers() -> None:
    calculation = dogma.calculate(fit())

    assert all(isinstance(key, int) for key in calculation["ship"]["attributes"])


def rate_of_fire(calculation: dogma.Calculation) -> float:
    return calculation["items"][0]["attributes"][RATE_OF_FIRE]["value"]


def test_skills_take_integer_keys() -> None:
    trained = dogma.calculate(fit(character={"skills": {GUNNERY: 5}}))
    untrained = dogma.calculate(fit(character={"skills": {GUNNERY: 0}}))

    assert rate_of_fire(trained) < rate_of_fire(untrained)


def test_skills_still_take_string_keys() -> None:
    """The WASM and JSON callers hand over string keys."""
    strings = dogma.calculate(fit(character={"skills": {"3300": 5}}))  # type: ignore[arg-type]
    integers = dogma.calculate(fit(character={"skills": {GUNNERY: 5}}))

    assert rate_of_fire(strings) == rate_of_fire(integers)


def test_outgoing_feeds_back_into_incoming() -> None:
    webifier = dogma.calculate(
        {
            "ship": {"type_id": RIFTER},
            "items": [
                {"type_id": 527, "slot": {"type": "medium", "index": 0}, "state": "active"}
            ],
        }
    )
    outgoing = webifier["outgoing"]
    assert outgoing["effects"]

    webbed = dogma.calculate(fit(incoming=outgoing))
    unwebbed = dogma.calculate(fit())

    assert (
        webbed["ship"]["attributes"][MAX_VELOCITY]["value"]
        < unwebbed["ship"]["attributes"][MAX_VELOCITY]["value"]
    )


def test_sources_are_only_reported_when_asked_for() -> None:
    skills: dogma.Fit = fit(character={"skills": {GUNNERY: 5}})

    without = dogma.calculate(skills)
    with_sources = dogma.calculate(skills, {"sources": True})

    assert "sources" not in without["items"][0]["attributes"][RATE_OF_FIRE]

    sources = with_sources["items"][0]["attributes"][RATE_OF_FIRE]["sources"]
    assert {"type": "skill", "type_id": GUNNERY} in [source["from"] for source in sources]


def test_reactive_armor_takes_a_profile_of_its_own() -> None:
    hardener: FitItem = {
        "type_id": REACTIVE_ARMOR_HARDENER,
        "slot": {"type": "low", "index": 0},
        "state": "active",
    }

    inert = dogma.calculate(fit(items=[hardener]))
    adapting = dogma.calculate(
        fit(items=[hardener], environment={"reactive_hardener": {"profile": {"kinetic": 1.0}}})
    )

    assert (
        adapting["ship"]["attributes"][ARMOR_KINETIC_RESONANCE]["value"]
        < inert["ship"]["attributes"][ARMOR_KINETIC_RESONANCE]["value"]
    )


def test_validate_reports_a_full_rack() -> None:
    extra: list[FitItem] = [
        {"type_id": AUTOCANNON, "slot": {"type": "high", "index": index}, "state": "active"}
        for index in range(1, 4)
    ]
    calculation = dogma.calculate(
        fit(items=extra, character={"skills": {}}), {"validate": True}
    )
    violations = calculation["violations"]

    assert {
        "target": {"type": "ship"},
        "rule": {"type": "slots", "slot": "high", "used": 4, "available": 3},
    } in violations


def test_validate_reports_a_missing_skill() -> None:
    calculation = dogma.calculate(fit(character={"skills": {}}), {"validate": True})
    violations = calculation["violations"]

    assert {
        "target": {"type": "ship"},
        "rule": {"type": "skill", "type_id": MINMATAR_FRIGATE, "required": 1, "level": 0},
    } in violations


def test_beacon_returns_a_projection() -> None:
    projection = dogma.beacon(RIFTER)

    assert isinstance(projection, dict)


def test_bad_fit_raises_value_error() -> None:
    with pytest.raises(ValueError):
        dogma.calculate({"ship": {"type_id": RIFTER}})  # type: ignore[typeddict-item]


def test_loading_the_sde_twice_raises() -> None:
    with pytest.raises(RuntimeError):
        dogma.load_sde(b"")


def test_a_failed_load_can_be_retried() -> None:
    script = f"""
import esf_dogma_engine as dogma

for load, path in ((dogma.load_sde, {str(SDE)!r}), (dogma.load_names, {str(NAMES)!r})):
    try:
        load(b"")
    except dogma.DataError:
        pass
    else:
        raise AssertionError("loading nothing did not raise")
    with open(path, "rb") as handle:
        load(handle.read())
"""
    subprocess.run([sys.executable, "-c", script], check=True)


@pytest.mark.parametrize(
    ("text", "format"),
    [
        ("[Rifter, My Rifter]\n200mm AutoCannon I, EMP S\n", "eft"),
        (f"fitting:{RIFTER}:{AUTOCANNON_200MM};1::", "dna"),
        ("%esf/1\nRifter\n200mm AutoCannon I :EMP S\n", "esf"),
        (f'{{"name": "Gun", "ship_type_id": {RIFTER}, "items": []}}', "esi_fitting"),
        (f'{{"killmail_id": 1, "victim": {{"ship_type_id": {RIFTER}}}}}', "esi_killmail"),
    ],
)
def test_imports_any_format(text: str, format: dogma.FitFormat) -> None:
    imported = dogma.import_fit(text)

    assert imported["format"] == format
    assert imported["fit"]["ship"]["type_id"] == RIFTER


def test_imports_an_esf_link() -> None:
    link = dogma.save_esf_link(dogma.load_esf("%esf/1\nRifter\n200mm AutoCannon I :EMP S\n"))

    assert dogma.import_fit(f"esf1:{link}")["format"] == "esf_link"


def test_importing_sets_the_character_and_states() -> None:
    imported = dogma.import_fit("[Rifter, Cloak]\n\n\nPrototype Cloaking Device I\n", {"skills": {GUNNERY: 3}})

    assert imported["fit"]["character"]["skills"] == {GUNNERY: 3}
    assert imported["fit"]["items"][0]["state"] == "online"


def test_importing_an_unknown_format_raises() -> None:
    with pytest.raises(dogma.MalformedFitError, match="known format"):
        dogma.import_fit("not a fit")


def test_importing_an_unknown_type_tells_which_name() -> None:
    with pytest.raises(dogma.UnknownTypeError) as error:
        dogma.import_fit("[Rifter, My Rifter]\nNot A Module\n")

    assert error.value.name == "Not A Module"
    assert error.value.type_id is None
    assert str(error.value) == "EFT: unknown type Not A Module"


def test_bad_input_is_still_a_value_error() -> None:
    with pytest.raises(ValueError):
        dogma.load_eft("not a fit")


def test_an_error_pickles_with_its_fields() -> None:
    with pytest.raises(dogma.NoSlotError) as error:
        dogma.load_eft("[Rifter, My Rifter]\nRifter\n")

    copy = pickle.loads(pickle.dumps(error.value))
    assert isinstance(copy, dogma.NoSlotError)
    assert copy.name == "Rifter"
    assert str(copy) == str(error.value)


def test_loads_an_eft() -> None:
    fit = dogma.load_eft("[Rifter, My Rifter]\n200mm AutoCannon I, EMP S\n")

    assert fit["ship"]["type_id"] == RIFTER
    assert fit["items"][0]["type_id"] == AUTOCANNON_200MM
    assert fit["items"][0]["slot"] == {"type": "high", "index": 0}
    assert fit["items"][0]["charge"] == {"type_id": EMP_S}


def test_an_eft_calculates() -> None:
    fit = dogma.load_eft("[Rifter, My Rifter]\n200mm AutoCannon I\n")
    fit["character"] = {"skills": {GUNNERY: 5}}

    calculation = dogma.calculate(fit)

    assert calculation["ship"]["attributes"][STRUCTURE_HP]["value"] > 0
    assert len(calculation["items"]) == 1


def test_an_eft_matches_names_in_another_language() -> None:
    """Only `names.dat` knows these; `sde.dat` holds English alone."""
    fit = dogma.load_eft("[Rifter, Mon Rifter]\nCanon Automatique 200mm I\n")

    assert fit["items"][0]["type_id"] == AUTOCANNON_200MM


def test_saves_an_eft() -> None:
    eft = "[Rifter, My Rifter]\n200mm AutoCannon I, EMP S\n"

    assert dogma.save_eft(dogma.load_eft(eft)) == eft


def test_saving_an_eft_of_an_unknown_type_raises() -> None:
    with pytest.raises(dogma.UnknownTypeError) as error:
        dogma.save_eft({"ship": {"type_id": -1}, "items": []})

    assert error.value.type_id == -1


def test_a_bad_eft_raises() -> None:
    with pytest.raises(dogma.MalformedFitError):
        dogma.load_eft("not a fit")


def test_loading_the_names_twice_raises() -> None:
    with pytest.raises(RuntimeError):
        dogma.load_names(b"")


def test_an_esi_fitting_round_trips() -> None:
    fitting: dogma.EsiFitting = {
        "name": "Gun",
        "description": "",
        "ship_type_id": RIFTER,
        "items": [
            {"flag": "HiSlot0", "quantity": 1, "type_id": AUTOCANNON_200MM},
            {"flag": "HiSlot0", "quantity": 1, "type_id": EMP_S},
        ],
    }

    fit = dogma.load_esi_fitting(fitting)
    assert fit["items"][0]["charge"] == {"type_id": EMP_S}
    assert dogma.save_esi_fitting(fit) == fitting


def test_a_killmail_gives_the_fit_of_the_ship_that_died() -> None:
    killmail: dogma.EsiKillmail = {
        "killmail_id": 1,
        "victim": {
            "ship_type_id": RIFTER,
            "items": [
                {"flag": 27, "item_type_id": AUTOCANNON_200MM, "quantity_destroyed": 1},
                {"flag": 27, "item_type_id": EMP_S, "quantity_dropped": 1},
            ],
        },
    }

    fit = dogma.load_esi_killmail(killmail)
    assert fit["name"] == "Killmail 1"
    assert fit["items"][0]["slot"] == {"type": "high", "index": 0}
    assert fit["items"][0]["charge"] == {"type_id": EMP_S}


def test_dna_gives_its_fit() -> None:
    fit = dogma.load_dna(f"fitting:{RIFTER}:{AUTOCANNON_200MM};2:{EMP_S};100::")

    assert fit["ship"]["type_id"] == RIFTER
    assert fit["items"][1]["slot"] == {"type": "high", "index": 1}
    assert fit["items"][2]["slot"] == {"type": "cargo"}


def test_dna_without_a_ship_raises() -> None:
    with pytest.raises(dogma.MalformedFitError):
        dogma.load_dna(f"{EMP_S};1::")


def test_dna_of_a_module_raises() -> None:
    with pytest.raises(dogma.NotAHullError) as error:
        dogma.load_dna(f"{AUTOCANNON}::")

    assert error.value.type_id == AUTOCANNON


def test_a_link_gives_its_fit() -> None:
    fit = dogma.load_link("v2", f"{RIFTER},Gun,\n27,{AUTOCANNON_200MM},1,{EMP_S},Active")

    assert fit["name"] == "Gun"
    assert fit["items"][0]["charge"] == {"type_id": EMP_S}


def test_a_link_of_an_unknown_version_raises() -> None:
    with pytest.raises(dogma.UnknownLinkVersionError) as error:
        dogma.load_link("v9", "")

    assert error.value.version == "v9"


def test_a_killmail_link_raises() -> None:
    with pytest.raises(dogma.KillmailLinkError):
        dogma.load_link("killmail", "")


def test_an_esf_round_trips() -> None:
    esf = "%esf/1\nRifter \"My Rifter\"\n\n200mm AutoCannon I :EMP S\n"
    fit = dogma.load_esf(esf)

    assert fit["ship"]["type_id"] == RIFTER
    assert dogma.save_esf(fit) == esf


def test_an_esf_link_round_trips() -> None:
    fit = dogma.load_esf("%esf/1\nRifter\n200mm AutoCannon I :EMP S\n")
    link = dogma.save_esf_link(fit)

    assert dogma.save_esf(dogma.load_esf_link(link)) == dogma.save_esf(fit)



def test_an_esf_binary_round_trips() -> None:
    fit = dogma.load_esf("%esf/1\nRifter\n200mm AutoCannon I :EMP S\n")
    data = dogma.save_esf_binary(fit)

    assert isinstance(data, bytes)
    assert dogma.save_esf(dogma.load_esf_binary(data)) == dogma.save_esf(fit)
    assert base64.urlsafe_b64encode(data).rstrip(b"=").decode() == dogma.save_esf_link(fit)


def test_bad_esf_binary_raises() -> None:
    with pytest.raises(dogma.MalformedFitError):
        dogma.load_esf_binary(b"\xff\x00")


def test_a_bad_esf_raises() -> None:
    with pytest.raises(dogma.UnknownTypeError, match="line 2"):
        dogma.load_esf("%esf/1\nNot A Ship\n")


def test_a_malformed_esf_tells_the_line() -> None:
    with pytest.raises(dogma.MalformedFitError) as error:
        dogma.load_esf('%esf/1\nRifter\n"\n')

    assert error.value.line == 3
