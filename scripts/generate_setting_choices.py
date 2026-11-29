#!/usr/bin/env python3
"""Write data/setting-choices.json: the named choices of settings whose values
are a fixed set rather than a quantity, for dropdowns in the editor; and
data/setting-descriptions.json: Hyprland's one-line description of each
catalogued setting, shown as row subtitles.

Sources:
- Hyprland's own option table (src/config/values/ConfigValues.cpp): integer
  options with an `OptionMap{{"name", value}, ...}` and string options whose
  description lists choices in brackets (`[dwindle/master/...]`).
- CURATED below: choices Hyprland documents only in prose, checked against its
  source, wiki and libinput.

Every entry is then checked against data/scalars.json for each catalogue
version: the setting must exist with the same type, and integer choices must
lie within the catalogue's bounds (others are dropped). Usage:

    scripts/generate_setting_choices.py <Hyprland source>/src/config/values/ConfigValues.cpp
    scripts/generate_setting_choices.py --check   # data file matches CURATED + itself
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "data" / "setting-choices.json"
DESCRIPTIONS = ROOT / "data" / "setting-descriptions.json"

TRANSFORMS = [[0, "Normal"], [1, "90°"], [2, "180°"], [3, "270°"], [4, "Flipped"],
              [5, "Flipped 90°"], [6, "Flipped 180°"], [7, "Flipped 270°"]]
CURATED = {
    "master:orientation": {"kind": "String", "options": ["left", "right", "top", "bottom", "center"]},
    "master:center_master_fallback": {"kind": "String", "options": ["left", "right", "top", "bottom"]},
    "master:new_status": {"kind": "String", "options": ["master", "slave", "inherit"]},
    "master:new_on_active": {"kind": "String", "options": ["before", "after", "none"]},
    "misc:force_default_wallpaper": {"kind": "Int", "options": [
        [-1, "Random"], [0, "Wallpaper 0 (no mascot)"], [1, "Wallpaper 1 (no mascot)"], [2, "Wallpaper 2"]]},
    "misc:initial_workspace_tracking": {"kind": "Int", "options": [
        [0, "Disabled"], [1, "Single-shot"], [2, "Persistent (child windows too)"]]},
    "input:float_switch_override_focus": {"kind": "Int", "options": [
        [0, "Disabled"], [1, "On tiled ↔ floating switches"], [2, "Also on floating ↔ floating switches"]]},
    "binds:focus_preferred_method": {"kind": "Int", "options": [
        [0, "History (recent windows first)"], [1, "Length (longer shared edges first)"]]},
    "binds:workspace_center_on": {"kind": "Int", "options": [
        [0, "The workspace"], [1, "The last active window"]]},
    "input:tablettool:eraser_button_mode": {"kind": "Int", "options": [
        [0, "Hardware default"], [1, "Send a button event"]]},
    "input:touchpad:drag_lock": {"kind": "Int", "options": [
        [0, "Disabled"], [1, "Enabled, with timeout"], [2, "Enabled, sticky"]]},
    "input:touchdevice:transform": {"kind": "Int", "options": TRANSFORMS},
    "input:tablet:transform": {"kind": "Int", "options": TRANSFORMS},
}


def entries(src):
    """(type, id, description, body) of every MS<Type>(...) declaration."""
    for match in re.finditer(r"MS<(\w+)>\(", src):
        i = j = match.end()
        depth, in_string = 1, False
        while depth:
            c = src[j]
            if in_string:
                if c == "\\":
                    j += 1
                elif c == '"':
                    in_string = False
            elif c == '"':
                in_string = True
            elif c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
            j += 1
        body = src[i:j - 1]
        strings = re.findall(r'"((?:[^"\\]|\\.)*)"', body)
        if len(strings) >= 2:
            yield match.group(1), strings[0], strings[1], body


def label(name):
    return name.replace("_", " ").capitalize()


def extracted(src):
    out = {}
    for kind, id_, description, body in entries(src):
        if "OptionMap" in body:
            pairs = re.findall(r'\{\s*"([^"]+)"\s*,\s*(-?\d+)\s*\}', body[body.index("OptionMap"):])
            if pairs:
                out[id_] = {"kind": kind, "options": [[int(v), label(n)] for n, v in pairs]}
                continue
        if kind == "String":
            listed = re.search(r"\[([^\]]+)\]", description)
            if listed and "/" in listed.group(1):
                parts = listed.group(1).split("/")
                out[id_] = {
                    "kind": kind,
                    "options": [p for p in parts if p and "<" not in p],
                    "custom": any("<" in p for p in parts),
                }
    return out


def filtered(choices):
    catalogue = json.loads((ROOT / "data" / "scalars.json").read_text())
    out = {}
    for setting in catalogue:
        entry = choices.get(setting["id"])
        if not entry or entry["kind"] != setting["kind"]:
            continue
        options = entry["options"]
        if entry["kind"] == "Int":
            low = setting["bounds"].get("min")
            high = setting["bounds"].get("max")
            options = [o for o in options
                       if (low is None or o[0] >= low) and (high is None or o[0] <= high)]
        if len(options) < 2:
            continue
        out.setdefault(setting["version"], {})[setting["id"]] = {**entry, "options": options}
    return out


def render(data):
    return json.dumps(data, indent=1, ensure_ascii=False, sort_keys=True) + "\n"


def main():
    if sys.argv[1:] == ["--check"]:
        data = json.loads(OUT.read_text())
        # Curated entries must survive filtering unchanged in the data file.
        expected = filtered(CURATED)
        for version, entries_ in expected.items():
            for id_, entry in entries_.items():
                if data.get(version, {}).get(id_) != entry:
                    sys.exit(f"{OUT.name}: {version} {id_} differs from CURATED")
        if render(data) != OUT.read_text():
            sys.exit(f"{OUT.name} is not in canonical form")
        descriptions = json.loads(DESCRIPTIONS.read_text())
        if render(descriptions) != DESCRIPTIONS.read_text() or not all(
            isinstance(v, str) and v for v in descriptions.values()
        ):
            sys.exit(f"{DESCRIPTIONS.name} is not in canonical form")
        print(f"{OUT.name}: {sum(len(v) for v in data.values())} entries checked")
        return
    source = Path(sys.argv[1]).read_text()
    data = filtered({**extracted(source), **CURATED})
    OUT.write_text(render(data))
    ids = {s["id"] for s in json.loads((ROOT / "data" / "scalars.json").read_text())}
    descriptions = {
        id_: re.sub(r"\\(.)", r"\1", description).strip()
        for _, id_, description, _ in entries(source)
        if id_ in ids and description.strip()
    }
    DESCRIPTIONS.write_text(render(descriptions))
    print(f"wrote {DESCRIPTIONS.name}: {len(descriptions)} descriptions")
    print(f"wrote {OUT.name}: " + ", ".join(f"{v} {len(e)}" for v, e in sorted(data.items())))


if __name__ == "__main__":
    main()
