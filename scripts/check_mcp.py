"""Optional end-to-end test with the official Python MCP client. Not an app dependency."""
import asyncio
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from contextlib import asynccontextmanager
from pathlib import Path
from time import perf_counter

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client
from pydantic import AnyUrl

ROOT = Path(__file__).resolve().parent.parent
CLI = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else ROOT / ".build/target/release/arbor-cli.exe"


@asynccontextmanager
async def client(storage: Path, handler=None, read=False):
    env = dict(os.environ, ARBOR_NATIVE_DATA=str(storage))
    args = ["mcp"] + (["--read-only"] if read else [])
    server = StdioServerParameters(command=str(CLI), args=args, env=env)
    async with stdio_client(server) as (rx, tx), ClientSession(rx, tx, message_handler=handler) as session:
        result = await session.initialize()
        assert result.capabilities.resources.subscribe
        tools = {t.name: t for t in (await session.list_tools()).tools}
        guidance = [result.instructions]
        font_guides = [result.instructions]
        edit = tools["preview_edit"].inputSchema["properties"]["edit"]["properties"]
        font_guides.append(edit["style"]["properties"]["font"]["description"])
        if not read:
            guidance.extend(tools[name].description for name in ("edit_document", "edit_figure"))
            font_guides.append(tools["create_template"].inputSchema["properties"]["design"]
                               ["properties"]["font"]["description"])
        for guide in font_guides:
            assert "Unless the user specifies otherwise, default the question font to 아리따 부리 (serif) for every template" in guide
            for mapping in ("serif = 아리따 부리", "sans = 본고딕", "dotum = 아리따 돋움", "malgun = 맑은 고딕"):
                assert guide and mapping in guide, mapping
        for entry in guidance:
            for rule in ("including figure-only requests", "geometry, graph shape and shaded regions",
                         "Never reproduce scanned stippling", "a uniform fill per tone",
                         "Preserve mathematically meaningful points",
                         "Directly edit every affected SVG", "Update all affected choices",
                         "Always state the new correct answer"):
                assert entry and rule in entry, rule
        visual = {"get_editor_state","get_ocr_data","list_figures","get_figure","render_page",
                  "render_question","get_layout","validate_document","preview_edit"}
        writes = {"edit_figure","insert_figure","delete_figure","set_figure_layout"}
        assert visual <= tools.keys()
        assert all(tools[name].annotations.readOnlyHint for name in visual)
        assert (writes.isdisjoint(tools) if read else writes <= tools.keys())
        assert len(tools) == (14 if read else 25)
        yield session


async def call(s: ClientSession, name, **params):
    result = await s.call_tool(name, params)
    assert not result.isError, result
    return json.loads(result.content[0].text)


async def run(folder: Path):
    notifications = asyncio.Queue()

    async def handler(message):
        v = getattr(message, "root", None)
        if getattr(v, "method", "") == "notifications/resources/updated":
            notifications.put_nowait(str(v.params.uri))

    async with client(folder, handler, True) as reader, client(folder) as writer:
        assert (await reader.call_tool("create_document", {"title": "읽기 전용"})).isError
        assert not await call(reader, "list_documents")
        d = await call(writer, "create_document", title="수학 한글 테스트")
        doc = d["id"]
        uri = AnyUrl(d["uri"])
        assert str((await reader.list_resources()).resources[0].uri) == str(uri)
        await reader.subscribe_resource(uri)
        first = await call(reader, "get_document", document_id=doc)
        assert first["schema_version"] == 3
        qid = first["items"][0]["id"]
        times = []
        for i in range(12):
            value = f"한글과 🌱 수식 $x^2$ · {i}"
            t = perf_counter()
            d = await call(writer, "edit_document", document_id=doc, revision=d["revision"], questions=[{"id": qid, "text": value}])
            assert await asyncio.wait_for(notifications.get(), timeout=3.0) == str(uri)
            current = json.loads((await reader.read_resource(uri)).contents[0].text)
            times.append(round((perf_counter()-t)*1000, 1))
            assert current["revision"] == d["revision"] and current["items"][0]["text"] == value
        print("12 push+read round trips in ms", times)
        stale = d["revision"]
        d = await call(writer, "edit_document", document_id=doc, revision=stale, title="실시간 수정 A")
        merged = await call(writer, "edit_document", document_id=doc, revision=stale, questions=[{"id": qid, "score": 5}])
        assert merged["merged"] and merged["title"] == d["title"]
        conflict = await writer.call_tool("edit_document", {"document_id": doc, "revision": stale, "title": "실시간 수정 B"})
        assert conflict.isError, conflict
        assert (await writer.call_tool("edit_document", {"document_id": doc, "revision": stale, "merge": False, "title": "Strict"})).isError
        templates = await call(reader, "list_templates")
        assert len(templates) == 13, [item["id"] for item in templates]
        assert {"anchor2", "just2"} <= {item["id"] for item in templates if item.get("native")}
        design = await call(writer, "create_template", design={"name": "산뜻한 학습지", "header": "band"})
        targets = [{"id": doc, "revision": merged["revision"]}]
        trial = await call(writer, "batch_edit", targets=targets, pattern="{nn}회 {title}", template_id=design["id"])
        assert trial[0]["changed"] and trial[0]["batch_id"] is None
        done = await call(writer, "batch_edit", targets=targets, pattern="{nn}회 {title}", template_id=design["id"], preview=False)
        restored = (await call(writer, "undo_batch", batch_id=done[0]["batch_id"]))[0]
        history = await call(reader, "review_history", document_id=doc)
        assert history["items"][0]["revision"] == restored["revision"]
        detail = await call(reader, "review_history", document_id=doc, event_id=history["items"][0]["id"])
        assert detail["changes"]
        d = await call(writer, "restore_revision", document_id=doc, revision=restored["revision"], target=stale)
        for fmt in ("arbor", "hybrid", "pdf"):
            data = await call(writer, "export_document", document_id=doc, revision=d["revision"], format=fmt)
            p = Path(data["path"])
            assert p.parent == folder / "outbox"
            assert hashlib.sha256(p.read_bytes()).hexdigest() == data["sha256"]
            if fmt != "pdf":
                checked = json.loads(subprocess.check_output([CLI, "check", p]))
                assert checked["schema_version"] == 3 and checked["ok"]
                # A new process and empty database receive only the exported file.
                target = folder / ("other-pc-" + fmt)
                imported = json.loads(subprocess.check_output(
                    [CLI, "import", p], env=dict(os.environ, ARBOR_NATIVE_DATA=str(target))))
                async with client(target) as other:
                    key = imported["id"]
                    history = await call(other, "review_history", document_id=key)
                    assert any(e["revision"] == stale for e in history["items"])
                    back = await call(other, "restore_revision", document_id=key,
                                      revision=imported["revision"], target=stale - 1)
                    assert back["revision"] == imported["revision"] + 1
                    prior = await call(other, "get_document", document_id=key)
                    assert prior["items"][0]["text"] == "한글과 🌱 수식 $x^2$ · 10"
                    await call(other, "restore_revision", document_id=key,
                               revision=back["revision"], target=imported["revision"])
        await reader.unsubscribe_resource(uri)
        print("MCP SDK sessions, subscription, conflict, batch/undo, restore and 3 exports passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="arbor-mcp-") as tmp:
        asyncio.run(run(Path(tmp)))
