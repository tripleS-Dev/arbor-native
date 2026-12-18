"""Native Windows UI <-> unmodified MCP Python SDK. Uses an isolated demo library.

The UI is launched by the PowerShell harness. Its QA hook injects character input
via egui's ordinary TextEdit event stream once it has drawn the MCP change.
"""
import asyncio
import json
import os
import time
from pathlib import Path

from pydantic import AnyUrl
from check_mcp import call, client


async def read_json(path: Path, seconds=18):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if path.exists():
            try:
                return json.loads(path.read_text(encoding="utf-8"))
            except (json.JSONDecodeError, PermissionError):
                pass
        if (log := path.with_name("gui.log")).exists():
            raise RuntimeError(log.read_text(encoding="utf-8"))
        await asyncio.sleep(0.02)
    raise TimeoutError(path)


async def run(root: Path):
    ready = await read_json(root / "live-ready.json")
    doc = ready["document_id"]
    uri = AnyUrl("arbor://documents/" + doc)
    notices = asyncio.Queue()

    async def handler(message):
        v = getattr(message, "root", None)
        if getattr(v, "method", "") == "notifications/resources/updated":
            notices.put_nowait((str(v.params.uri), time.time_ns() // 1_000_000))

    async with client(root / "ui-library", handler) as session:
        window = (await call(session, "get_editor_state"))["active"]
        assert window and window["document_id"] == doc and window["page"] == 1, window
        await session.subscribe_resource(uri)
        initial = await call(session, "get_document", document_id=doc)
        item = initial["items"][0]
        assert item["id"] == ready["question_id"] and ready["revision"] == initial["revision"]
        inserted = "MCP 수정 · "
        typed = "편집기 입력 · "
        start_ms = time.time_ns() // 1_000_000
        reply = await call(session, "edit_document", document_id=doc, revision=ready["revision"],
                           questions=[{"id": item["id"], "text": inserted + item["text"]}])
        assert reply["revision"] == ready["revision"] + 1
        while True:
            url, notified_ms = await asyncio.wait_for(notices.get(), 10)
            assert url == str(uri)
            snapshot = json.loads((await session.read_resource(uri)).contents[0].text)
            if snapshot["revision"] > reply["revision"]:
                break
        expected = inserted + typed + item["text"]
        assert snapshot["items"][0]["text"] == expected, (snapshot["items"][0]["text"], expected)
        result = await read_json(root / "live-result.json")
        assert result["revision"] == snapshot["revision"] == reply["revision"] + 1
        assert result["cursor"] == len(inserted + typed) and result["selection"] == 0 and result["page"] == 0, result
        # The preedit is visible to the typing user but must not become a
        # revision. Change the same question from MCP while that syllable is
        # being composed, then verify that the IME commits in the right place.
        assert await read_json(root / "live-composing.json") == result["revision"]
        for _ in range(50):
            window = (await call(session, "get_editor_state", document_id=doc))["active"]
            if window and window["dirty"]:
                break
            await asyncio.sleep(0.02)
        assert window["question_id"] == item["id"] and window["stale"] and "selected_text" not in window, window
        writing = await call(session, "get_document", document_id=doc)
        assert writing["revision"] == result["revision"] and writing["items"][0]["text"] == expected
        tail = " · MCP 후속"
        concurrent = await call(session, "edit_document", document_id=doc, revision=writing["revision"],
                                questions=[{"id": item["id"], "text": expected + tail}])
        merged = await read_json(root / "live-ime.json")
        after = inserted + typed + "한글 " + item["text"] + tail
        assert merged["revision"] == concurrent["revision"] + 1 and merged["text"] == after, merged
        assert merged["cursor"] == len(inserted + typed + "한글 "), merged
        for action, value in [("undo", expected + tail), ("redo", after)]:
            (root / (action + "-request")).touch()
            observed = await read_json(root / ("live-" + action + ".json"))
            active = json.loads((await session.read_resource(uri)).contents[0].text)
            assert observed["selection"] == observed["page"] == 0, observed
            assert observed["revision"] == active["revision"]
            assert observed["text"] == active["items"][0]["text"] == value, (observed, value)
        await session.unsubscribe_resource(uri)
        report = {
            "mcp_to_canvas_ms": result["received_ms"] - start_ms,
            "canvas_to_notice_ms": notified_ms - result["received_ms"],
            "both_rendered_ms": result["rendered_ms"] - start_ms,
            "ime_concurrent_merge_and_undo_redo": True,
            **{k: result[k] for k in ("cursor", "selection", "page", "revision")},
        }
        (root / "timings.json").write_text(json.dumps(report), encoding="utf-8")
        print("MCP -> Windows editing widget -> MCP resource and canvas OK", report)


if __name__ == "__main__":
    asyncio.run(run(Path(os.environ["ARBOR_LIVE_QA"])))
