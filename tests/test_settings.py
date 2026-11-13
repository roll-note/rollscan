import json
from pathlib import Path

import pytest

from film_scanner.settings import (FILMS, Settings, SettingsStore, default_out_dir,
                                   format_key)


def test_format_key_maps_frames():
    assert format_key("35mm", "standard") == "35mm"
    assert format_key("35mm", "panoramic") == "pano"
    assert format_key("120", "6x7") == "6x7"


def test_frame_must_match_film():
    with pytest.raises(ValueError):
        format_key("35mm", "6x7")


def test_defaults_on_first_run(tmp_path):
    s = SettingsStore(tmp_path / "settings.json").load()
    assert (s.film, s.frame, s.polarity, s.frames, s.start, s.port) == \
        ("35mm", "standard", "negative", 36, 1, None)
    assert s.frame in FILMS[s.film]


def test_update_saves_and_reloads(tmp_path):
    store = SettingsStore(tmp_path / "settings.json")
    store.update(name="roll42", frames=24, port="/dev/ttyACM1")
    s = SettingsStore(tmp_path / "settings.json").load()
    assert (s.name, s.frames, s.port) == ("roll42", 24, "/dev/ttyACM1")


def test_update_rejects_unknown_frame(tmp_path):
    with pytest.raises(ValueError):
        SettingsStore(tmp_path / "settings.json").update(frame="6x7")


def test_changing_film_resets_frame_to_first_size(tmp_path):
    store = SettingsStore(tmp_path / "settings.json")
    store.update(frame="panoramic")
    s = store.update(film="120")
    assert s.frame == "6x45"


@pytest.mark.parametrize("content", ["{not json", json.dumps({"bogus": 1, "frames": "x", "film": "8mm"})])
def test_corrupt_settings_fall_back_to_defaults(tmp_path, content):
    p = tmp_path / "settings.json"
    p.write_text(content)
    s = SettingsStore(p).load()
    assert (s.film, s.frames) == ("35mm", 36)


def test_default_out_dir_under_wsl(tmp_path):
    assert default_out_dir(is_wsl=True, windows_pictures=lambda: tmp_path) == tmp_path / "Film scans"


def test_default_out_dir_wsl_without_windows_falls_back():
    assert default_out_dir(is_wsl=True, windows_pictures=lambda: None) == \
        Path.home() / "Pictures" / "film-scans"


def test_saved_120_frame_reloads(tmp_path):
    store = SettingsStore(tmp_path / "settings.json")
    store.update(film="120", frame="6x7")
    s = SettingsStore(tmp_path / "settings.json").load()
    assert (s.film, s.frame, s.format) == ("120", "6x7", "6x7")


def test_changing_format_sets_its_usual_frame_count(tmp_path):
    store = SettingsStore(tmp_path / "settings.json")
    assert store.update(film="120").frames == 15          # 6x4.5, the first 120 size
    assert store.update(frame="6x9").frames == 8
    assert store.update(film="35mm", frame="panoramic").frames == 21
    assert store.update(frame="standard").frames == 36


def test_a_frame_count_you_typed_is_kept(tmp_path):
    store = SettingsStore(tmp_path / "settings.json")
    store.update(frames=20)
    assert store.update(film="120", frame="6x6").frames == 20


def test_frames_given_with_the_format_change_win(tmp_path):
    store = SettingsStore(tmp_path / "settings.json")
    assert store.update(film="120", frame="6x7", frames=5).frames == 5


def test_a_usual_count_from_another_format_still_follows(tmp_path):
    # settings saved before counts followed the format: panoramic with 35mm's 36
    p = tmp_path / "settings.json"
    p.write_text(json.dumps({"film": "35mm", "frame": "panoramic", "frames": 36}))
    assert SettingsStore(p).update(film="120").frames == 15
