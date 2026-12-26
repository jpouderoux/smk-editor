"""Names, licences and licence texts of the libraries that are in the program. usage: third_party.py TARGET > file"""
import json, pathlib, subprocess, sys

meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version=1", "--locked", "--filter-platform", sys.argv[1]]))
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
seen, todo = set(), [meta["resolve"]["root"]]
while todo:  # what the program uses, without what only builds it
    for d in nodes[todo.pop()]["deps"]:
        if any(k["kind"] is None for k in d["dep_kinds"]) and d["pkg"] not in seen:
            seen.add(d["pkg"])
            todo.append(d["pkg"])
print("Libraries in SMK Editor, with their licences\n")
for p in sorted((p for p in meta["packages"] if p["id"] in seen), key=lambda p: p["name"]):
    print("=" * 100 + f"\n{p['name']} {p['version']}   {p['license'] or 'see below'}   {p['repository'] or ''}\n")
    folder = pathlib.Path(p["manifest_path"]).parent
    texts = {f for pattern in ("LICEN[CS]E*", "COPYING*", "NOTICE*", "*/LICENSE*") for f in folder.glob(pattern) if f.is_file()}
    for f in sorted(texts):
        print(f"--- {f.relative_to(folder)}\n{f.read_text(errors='replace').strip()}\n")
