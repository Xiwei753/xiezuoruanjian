#!/usr/bin/env python3
"""Exercise the MCP read surface using only the checked-in synthetic chapters.

Usage: python3 apps/sujian_mcp/tests/stdio_read_smoke.py /abs/path/to/sujian_mcp
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


FIXTURE = Path(__file__).resolve().parents[3] / "fixtures" / "sample_data"
READ_TOOLS = set(
    """list_projects list_volumes list_chapters read_chapter search list_starmaps
    get_starmap_graph list_global_starmap_materials list_global_starmap_material_references
    list_tags list_bindings_for_target list_links_for_source find_backlinks list_text_anchors
    get_contribution_stats""".split()
)


class Mcp:
    def __init__(self, binary, root, scope, log):
        # Never inherit the calling shell's workspace, authentication or identity.
        env = {key: val for key, val in os.environ.items() if not key.startswith("SUJIAN_")}
        env["HOME"] = str(root / "home")
        env["XDG_CONFIG_HOME"] = str(root / "config")
        env["XDG_DATA_HOME"] = str(root / "data")
        env["XDG_CACHE_HOME"] = str(root / "cache")
        env["XDG_STATE_HOME"] = str(root / "state")
        env["XDG_RUNTIME_DIR"] = str(root / "runtime")
        env["GIT_TERMINAL_PROMPT"] = "0"
        self.process = subprocess.Popen(
            [binary, "--app-data-root", str(root), "--projects-root", str(root / "projects"),
             *scope],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=log,
            text=True, encoding="utf-8", env=env, cwd=root,
        )
        self.serial = 0
        self.calls = 0
        self.read_tools = set()
        self.info = self.ok(self.rpc("initialize", {
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": {"name": "sujian-read-smoke", "version": "1.0"}
        }))
        self.send({"method": "notifications/initialized"})

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.process.stdin.close()
        try:
            self.process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.process.terminate()
            self.process.wait(timeout=5)
        self.process.stdout.close()

    def send(self, request):
        self.process.stdin.write(json.dumps({"jsonrpc": "2.0", **request}) + "\n")
        self.process.stdin.flush()

    def rpc(self, method, params=None):
        self.serial += 1
        self.send({"id": self.serial, "method": method, "params": params or {}})
        while line := self.process.stdout.readline():
            response = json.loads(line)
            if response.get("id") == self.serial:
                return response
        raise AssertionError(f"server closed before replying to {method}")

    def tool(self, name, arguments=None):
        self.calls += 1
        if name in READ_TOOLS:
            self.read_tools.add(name)
        return self.rpc("tools/call", {"name": name, "arguments": arguments or {}})

    @staticmethod
    def ok(response):
        assert "error" not in response, response
        result = response["result"]
        assert not (isinstance(result, dict) and result.get("isError")), response
        return result

    def call(self, name, arguments=None):
        result = self.ok(self.tool(name, arguments))
        return result["structuredContent"]

    def rejects(self, name, arguments, text=None):
        response = self.tool(name, arguments)
        if "error" in response:
            error = response["error"]
            assert isinstance(error["code"], int), response
            assert error["message"], response
            message = error["message"]
        else:
            result = response["result"]
            assert result.get("isError") is True, response
            message = " ".join(block.get("text", "") for block in result.get("content", []))
            assert message, response
        if text is not None:
            assert text in message, response


def source_bytes(root):
    return {
        path.relative_to(root): hashlib.sha256(path.read_bytes()).hexdigest()
        for path in root.rglob("chapter.md")
    }


def seed(root):
    # Copy metadata, not chapter body. The latter remains the repo's static sample.
    for src in FIXTURE.rglob("*"):
        dest = root / src.relative_to(FIXTURE)
        if src.is_dir():
            dest.mkdir(parents=True, exist_ok=True)
        elif src.name == "chapter.md":
            dest.symlink_to(src)
        else:
            shutil.copyfile(src, dest)


def run(binary, baseline=False, material_fixture=None):
    with tempfile.TemporaryDirectory(prefix="sujian-mcp-reads-") as tmp:
        root = Path(tmp)
        seed(root)
        before = source_bytes(FIXTURE)
        with (root / "stderr").open("w+", encoding="utf-8") as log:
            try:
                run_checks(binary, root, log, baseline)
            except Exception:
                log.seek(0)
                print(log.read(), file=sys.stderr)
                raise
        assert before and source_bytes(FIXTURE) == before
    if material_fixture is not None:
        run_global_material_checks(binary, material_fixture)


def run_checks(binary, root, log, baseline):
    project = {"projectId": "proj1"}
    first = {**project, "volumeId": "vol1", "chapterId": "chap1"}
    obj = {"kind": "chapter", "projectId": "proj1", "objectId": "chap1"}
    obj2 = {"kind": "chapter", "projectId": "proj1", "objectId": "chap2"}
    with Mcp(binary, root, ["--project-id", "proj1"], log) as server:
        assert server.info["serverInfo"]["name"] == "sujian_mcp"
        assert "tools" in server.info["capabilities"]
        assert not ({"resources", "prompts"} & server.info["capabilities"].keys())
        listed = {entry["name"]: entry for entry in server.ok(server.rpc("tools/list"))["tools"]}
        assert READ_TOOLS <= listed.keys()
        assert not any(n.startswith(("write_chapter", "save_chapter", "update_chapter_body"))
                       for n in listed)
        print(f"tools/list: {len(listed)} tools ({len(READ_TOOLS)} read tools); no resources/prompts")
        assert server.ok(server.rpc("resources/list")) == {"resources": []}
        assert server.ok(server.rpc("prompts/list")) == {"prompts": []}
        assert server.rpc("ping")["result"] == {}
        assert [p["id"] for p in server.call("list_projects")] == ["proj1"]
        assert [v["id"] for v in server.call("list_volumes", project)] == ["vol1"]
        assert {c["chapterId"] for c in server.call("list_chapters")} == {"chap1", "chap2"}
        for chapter in server.call("list_chapters", project):
            assert "content" not in chapter and chapter["volumeId"] == "vol1"
        chapter = server.call("read_chapter", {**first, "maxChars": 5})
        assert chapter["content"] == "Hello" and chapter["nextOffsetChars"] == 5
        body = server.call("read_chapter", {**first, "offsetChars": 5})
        body_path = FIXTURE / "projects/proj1/volumes/vol1/chapters/chap1/chapter.md"
        assert chapter["content"] + body["content"] == body_path.read_text()
        assert body["nextOffsetChars"] is None
        assert server.call("read_chapter", {"projectId": "proj1", "chapterId": "chap1"})[
            "volumeId"] == "vol1"
        server.rejects("read_chapter", {**first, "offsetChars": 99999})
        server.rejects("read_chapter", {**first, "volumeId": "wrong-volume"})
        server.rejects("read_chapter", {**first, "maxChars": "not-a-number"})
        server.rejects("list_volumes", {"projectId": "not-this-project"})
        assert server.call("list_tags", project) == []
        assert server.call("list_bindings_for_target", {**project, "target": obj}) == []
        assert server.call("list_links_for_source", {"source": obj}) == []
        assert server.call("find_backlinks", {"target": {"objectRef": obj2}}) == []
        assert server.call("list_text_anchors", {**project, "chapterId": "chap1"}) == []
        tag = server.call("create_tag", {**project, "name": "MCP smoke tag"})
        assert any(row["tagId"] == tag["tagId"] for row in server.call("list_tags", project))
        server.call("set_tag_bindings", {**project, "target": obj, "tagIds": [tag["tagId"]]})
        assert server.call("list_bindings_for_target", {**project, "target": obj})[0]["tagId"] == tag["tagId"]
        link = server.call("create_object_link", {"source": obj, "target": {"objectRef": obj2}})
        assert link["linkId"] in {row["linkId"] for row in server.call("list_links_for_source", {"source": obj})}
        assert link["linkId"] in {row["linkId"] for row in server.call("find_backlinks", {"target": {"objectRef": obj2}})}
        server.rejects("find_backlinks", {"target": {"type": "external", "uri": "https://example.invalid"}})
        stats = server.call("get_contribution_stats", {
            **project, "startDate": "2026-01-01", "endDate": "2026-01-03", "actor": "ai",
        })
        assert isinstance(stats, (list, dict))
        invalid_dates = {**project, "startDate": "wrong", "endDate": "2026-01-03"}
        if baseline:
            assert server.call("get_contribution_stats", invalid_dates)["range"]["startDate"] == "wrong"
            print("KNOWN FAIL: contribution stats accepts an invalid calendar date")
        else:
            server.rejects("get_contribution_stats", invalid_dates, "YYYY-MM-DD")
            server.rejects("get_contribution_stats", {
                **project, "startDate": "2026-02-29", "endDate": "2026-03-01"
            }, "YYYY-MM-DD")
            server.rejects("get_contribution_stats", {
                **project, "startDate": "2026-02-01", "endDate": "2026-01-01"
            }, "startDate must not be after endDate")
            assert server.call("get_contribution_stats", {
                **project, "startDate": "2024-02-29", "endDate": "2024-02-29"
            })["range"] == {"startDate": "2024-02-29", "endDate": "2024-02-29"}
        assert server.call("list_starmaps") == []
        server.rejects("get_starmap_graph", {"starmapId": "missing"})

        # Metadata graph setup only; no tools modifying chapter bodies are used.
        created = server.call("create_starmap", {"title": "MCP smoke chart"})
        map_id = created.get("starmapId") or created["starmap"]["starmapId"]
        assert any(m["starmapId"] == map_id for m in server.call("list_starmaps", project))
        graph = server.call("get_starmap_graph", {"starmapId": map_id})
        assert graph["starmapId"] == map_id and graph["nodes"] == []
        node = server.call("create_starmap_node", {"starmapId": map_id, "title": "Smoke node"})
        assert server.call("get_starmap_graph", {"starmapId": map_id})["nodes"][0]["id"] == node["id"]
        assert isinstance(server.call("list_global_starmap_materials", {"starmapId": map_id}), list)
        server.rejects("list_global_starmap_material_references", {
            "starmapId": map_id, "nodeId": node["id"],
        }, "not backed by a workspace-global material")

        # Use freshly created searchable titles available even in a test root without
        # a persisted body index. Both have the same unsegmented ASCII prefix.
        for title in ("mcpauditneedle Alpha", "mcpauditneedle Beta"):
            server.call("create_starmap_node", {"starmapId": map_id, "title": title})
        query = {"query": "mcpauditneedle", "scope": "starmapNode", "limit": 1}
        response = server.ok(server.tool("search", query))
        legacy = json.loads(response["content"][0]["text"])
        assert isinstance(legacy, list), response
        page = response["structuredContent"]
        if baseline:
            assert page == legacy == [], response
            print("KNOWN FAIL: search has no index or cursor, even after adding two matching nodes")
        else:
            assert len(legacy) == 1 and page["items"] == legacy and page["nextCursor"], response
            second = {**query, "cursor": page["nextCursor"]}
            next_page = server.call("search", second)
            assert len(next_page["items"]) == 1 and next_page["nextCursor"] is None, next_page
            assert next_page["items"][0]["objectId"] != page["items"][0]["objectId"]
            assert server.call("search", {**query, "query": "absentmcpneedle"}) == {
                "items": [], "nextCursor": None,
            }
            body_search = server.call("search", {"query": "Hello", "scope": "chapterBody"})
            assert [row["target"]["chapterId"] for row in body_search["items"]] == ["chap1"], body_search
            assert body_search["items"][0]["byteStart"] == 0
            tags_search = server.call("search", {"query": "MCP smoke tag", "scope": "annotationTag"})
            assert any(row["objectId"].endswith(tag["tagId"]) for row in tags_search["items"]), tags_search

        assert server.read_tools == READ_TOOLS, READ_TOOLS - server.read_tools
        print(f"stdio: {len(server.read_tools)} read tools, {server.calls} calls total")


def run_global_material_checks(binary, fixture):
    ids = json.loads((fixture / "fixture-address.json").read_text())
    with tempfile.TemporaryDirectory(prefix="sujian-mcp-global-read-") as tmp:
        root = Path(tmp)
        (root / "projects").mkdir()
        for folder in ("app-meta", "starmaps"):
            shutil.copytree(fixture / folder, root / folder)
        with (root / "stderr").open("w+", encoding="utf-8") as log:
            with Mcp(binary, root, ["--root-starmap-id", ids["rootStarmapId"]], log) as server:
                params = {"starmapId": ids["rootStarmapId"]}
                material = server.call("list_global_starmap_materials", params)
                assert any(row["assetId"] == ids["assetId"] and row["nodeId"] == ids["nodeId"]
                           for row in material), material
                refs = server.call("list_global_starmap_material_references", {
                    **params, "nodeId": ids["nodeId"],
                })
                assert any(row["nodeId"] == ids["placementId"] and row["starmapId"] == ids["childId"]
                           for row in refs), refs
                print("global materials: source listing and reverse references verified")


if __name__ == "__main__":
    cli = argparse.ArgumentParser()
    cli.add_argument("binary", type=Path)
    cli.add_argument("--baseline", action="store_true")
    cli.add_argument("--material-fixture", type=Path)
    args = cli.parse_args()
    run(str(args.binary.resolve()), args.baseline, args.material_fixture)
