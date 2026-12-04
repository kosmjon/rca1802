"""Generate config/presets.json from the JSON files present in config/.

Run from the `emulator` folder (build-web.cmd does this automatically):
    python web/gen-presets.py

Each *.json file in config/ becomes one preset entry.  The label is derived
from the filename: hyphens and underscores become spaces, each word is
capitalised, and the .json extension is dropped.  "default.json" always sorts
first; the rest are alphabetical.

If a config file contains a top-level "_label" or "_description" key, those
override the auto-generated label / provide a description.  Those keys are
stripped before the config is used by the emulator (the browser's loadPresets
reads them from the manifest, not from the config file itself).
"""
import json
import pathlib
import re

HERE = pathlib.Path(__file__).parent
CONFIG = HERE.parent / "config"
OUT = CONFIG / "presets.json"


def label_from_name(stem: str) -> str:
    """'diskless-rom' -> 'Diskless Rom', 'enhvidmon' -> 'Enhvidmon', etc."""
    return " ".join(w.capitalize() for w in re.split(r"[-_ ]+", stem))


def load_meta(path: pathlib.Path) -> tuple[str, str]:
    """Return (label, description) from the file, with auto-label fallback."""
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        label = data.get("display_name", label_from_name(path.stem))
        desc = data.get("_description", "")
    except Exception:
        label = label_from_name(path.stem)
        desc = ""
    return label, desc


def main():
    files = sorted(CONFIG.glob("*.json"), key=lambda p: (p.stem != "default", p.stem))
    # Skip presets.json itself (we're generating it).
    files = [f for f in files if f.stem != "presets"]

    presets = []
    for f in files:
        label, desc = load_meta(f)
        entry = {"file": f.name, "label": label}
        if desc:
            entry["description"] = desc
        presets.append(entry)

    OUT.write_text(json.dumps(presets, indent=2) + "\n", encoding="utf-8")
    print(f"generated presets.json ({len(presets)} preset(s))")
    for p in presets:
        print(f"  {p['file']:30s}  {p['label']}")


if __name__ == "__main__":
    main()
