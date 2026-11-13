from film_scanner.formats import FORMATS


def test_35mm_pitch_is_1630():
    assert FORMATS["35mm"].pitch_steps == 1630


def test_6x6_uses_roller():
    assert FORMATS["6x6"].steps_per_mm == 2038 / 47.1


def test_all_formats_present():
    assert set(FORMATS) == {"35mm", "pano", "6x45", "6x6", "6x7", "6x9"}
