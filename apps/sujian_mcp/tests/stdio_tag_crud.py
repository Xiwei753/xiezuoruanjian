#!/usr/bin/env python3
"""Exercise project tag CRUD through the actual MCP stdio entry point."""

import argparse
import json
from pathlib import Path
import sys
import tempfile

from stdio_read_smoke import FIXTURE, Mcp, seed, source_bytes


def run(binary, root, log):
    project = {"projectId": "proj1"}
    other_project = {"projectId": "proj2"}
    other = root / "projects" / "proj2"
    other.mkdir()
    (other / "project.json").write_text(json.dumps({
        "id": "proj2",
        "title": "隔离测试作品",
        "created_at": "2023-10-01T12:00:00Z",
        "updated_at": "2023-10-01T12:00:00Z",
    }), encoding="utf-8")

    with Mcp(binary, root, ["--project-id", "proj2"], log) as mcp:
        other_tag = mcp.call("create_tag", {**other_project, "name": "人物"})

    with Mcp(binary, root, ["--project-id", "proj1"], log) as mcp:
        tools = {t["name"]: t for t in mcp.ok(mcp.rpc("tools/list"))["tools"]}
        assert {"list_tags", "create_tag", "rename_tag", "update_tag", "delete_tag"} <= tools.keys()
        assert set(tools["update_tag"]["inputSchema"]["required"]) == {"projectId", "tagId"}
        assert not any(t.startswith(("write_chapter", "save_chapter", "update_chapter_body"))
                       for t in tools)

        assert mcp.call("list_tags", project) == []
        tag = mcp.call("create_tag", {**project, "name": " 人物 ", "color": " #224466 "})
        ref = {**project, "tagId": tag["tagId"]}
        assert (tag["name"], tag["color"]) == ("人物", "#224466")
        conflict = mcp.call("create_tag", {**project, "name": "势力"})
        mcp.rejects("create_tag", {**project, "name": "人物"}, "already exists")

        chart = mcp.call("create_starmap", {"title": "标签回归星图"})
        node = mcp.call("create_starmap_node", {"starmapId": chart["starmapId"], "title": "标签回归节点"})
        target = {"kind": "nodeAsset", **project, "objectId": node["assetId"]}
        bindings_query = {**project, "target": target}
        mcp.call("set_tag_bindings", {**bindings_query, "tagIds": [tag["tagId"]]})
        binding, = mcp.call("list_bindings_for_target", bindings_query)
        assert binding["tagId"] == tag["tagId"]

        mcp.rejects("update_tag", ref)
        mcp.rejects("update_tag", {**ref, "name": "势力", "color": "#ffffff"}, "already exists")
        mcp.rejects("update_tag", {**ref, "name": "   ", "color": "#ffffff"}, "non-empty")
        assert {
            row["tagId"]: row for row in mcp.call("list_tags", project)
        } == {tag["tagId"]: tag, conflict["tagId"]: conflict}
        assert mcp.call("update_tag", {**ref, "name": "人物", "color": "#224466"}) == tag

        recolored = mcp.call("update_tag", {**ref, "color": "#776655"})
        assert (recolored["name"], recolored["color"]) == ("人物", "#776655")
        renamed = mcp.call("rename_tag", {**ref, "name": "角色"})
        assert (renamed["name"], renamed["color"]) == ("角色", "#776655")
        rewritten = mcp.call("update_tag", {**ref, "name": "主要人物", "color": None})
        assert (rewritten["tagId"], rewritten["name"], rewritten["color"]) == (tag["tagId"], "主要人物", None)
        assert mcp.call("list_bindings_for_target", bindings_query) == [binding]

        mcp.rejects("create_tag", {**other_project, "name": "越权"})
        other_ref = {**other_project, "tagId": other_tag["tagId"]}
        mcp.rejects("update_tag", {**other_ref, "name": "越权"})
        mcp.rejects("rename_tag", {**other_ref, "name": "越权"})
        mcp.rejects("delete_tag", other_ref)
        foreign_ref = {**project, "tagId": other_tag["tagId"]}
        mcp.rejects("update_tag", {**foreign_ref, "name": "越权"}, "does not exist")
        mcp.rejects("delete_tag", {**project, "tagId": "../proj2/" + other_tag["tagId"]})
        assert not mcp.call("delete_tag", foreign_ref)["deleted"]

    with Mcp(binary, root, ["--project-id", "proj1"], log) as mcp:
        values = {row["tagId"]: row for row in mcp.call("list_tags", project)}
        assert values[tag["tagId"]] == rewritten
        assert mcp.call("delete_tag", ref)["deleted"]
        assert mcp.call("list_tags", project) == [conflict]
        assert mcp.call("list_bindings_for_target", bindings_query) == []
        assert not mcp.call("delete_tag", ref)["deleted"]
        mcp.rejects("update_tag", {**ref, "color": "#ffffff"}, "does not exist")
        graph = mcp.call("get_starmap_graph", {"starmapId": chart["starmapId"]})
        assert any(n["assetId"] == node["assetId"] for n in graph["nodes"])

    with Mcp(binary, root, ["--project-id", "proj2"], log) as mcp:
        assert mcp.call("list_tags", other_project) == [other_tag]
    print("MCP tag CRUD passed: reload, color clear, rename compatibility, bindings, and cross-project isolation")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    args = parser.parse_args()
    before = source_bytes(FIXTURE)
    with tempfile.TemporaryDirectory(prefix="sujian-mcp-tags-") as directory:
        root = Path(directory)
        seed(root)
        with (root / "stderr").open("w+", encoding="utf-8") as log:
            try:
                run(str(args.binary.resolve()), root, log)
            except Exception:
                log.seek(0)
                print(log.read(), file=sys.stderr)
                raise
    assert before and source_bytes(FIXTURE) == before


if __name__ == "__main__":
    main()
