"""Verify editing on a moved question, paper drafts, and actual conflict-copy UI."""
import asyncio
import os
from pathlib import Path

from check_live import read_json
from check_mcp import call, client


async def run(root: Path):
    async def stage(name):
        return await read_json(root / f"fields-{name}.json")

    ready = await stage("ready")
    doc = ready["id"]
    async with client(root / "ui-library") as s:
        initial = await call(s, "get_document", document_id=doc)
        window = (await call(s, "get_editor_state", document_id=doc))["active"]
        assert window["question_id"] == ready["question"] and window["number"] == 1, window
        assert window["selection"] == {"start": 2, "end": 3}, window
        assert window["selected_text"] == initial["items"][0]["text"][2:3], window
        latest = await call(s, "edit_document", document_id=doc, revision=ready["revision"],
                            structure={"action": "move", "id": ready["question"], "position": 5})
        moved = await stage("moved")
        assert moved == {"page": 1, "selection": 4, "cursor": [2, 3], "question": ready["question"]}, moved
        draft = await stage("draft")
        assert draft["title"] == initial["title"] and draft["revision"] == latest["revision"]
        new_title = initial["title"] + " 서버"
        remote = await call(s, "edit_document", document_id=doc, revision=latest["revision"], title=new_title)
        merged = await stage("merged")
        assert merged["revision"] == remote["revision"] + 1, merged
        assert merged["title"] == "로컬 " + new_title, merged
        overlap = await stage("overlap")
        collision = await call(s, "edit_document", document_id=doc, revision=overlap["revision"], title="BETA")
        conflict = await stage("conflict")
        assert conflict["remote"] == collision["revision"] and conflict["current"] == "ALPHA", conflict
        (root / "copy-request").touch()
        copy = await stage("copy")
        assert doc != copy["id"] and copy["title"] == "ALPHA"
        left = await call(s, "get_document", document_id=doc)
        right = await call(s, "get_document", document_id=copy["id"])
        assert left["title"] == "BETA" and right["title"] == "ALPHA"
        assert left["items"] == right["items"]
        (root / "cursor-request").touch()
        selection = await stage("cursor")
        assert selection["caret"] == 2, selection
        remote = await call(s, "edit_document", document_id=copy["id"],
                            revision=selection["revision"], title="MCP ALPHA")
        mapped = await stage("mapped")
        assert mapped == {"focused": True, "caret": 6}, mapped
        inserted = await stage("inserted")
        assert inserted == {"title": "MCP AL삽입PHA", "revision": remote["revision"] + 1}, inserted
        assert (await call(s, "get_document", document_id=copy["id"]))["title"] == inserted["title"]
        # While the first row is being dragged, move the last item to the
        # beginning via MCP. The release must act on the held ID, not row 0.
        original_order = [q["id"] for q in right["items"]]
        held = await stage("held")
        assert held == {"question": original_order[0], "revision": inserted["revision"]}, held
        moved = await call(s, "edit_document", document_id=copy["id"], revision=held["revision"],
                           structure={"action": "move", "id": original_order[-1], "position": 1})
        expected = [original_order[-1], *original_order[1:3], original_order[0], *original_order[3:-1]]
        released = await stage("released")
        assert released == {"order": expected, "selected": 3, "revision": moved["revision"] + 1}, released
        latest = await call(s, "get_document", document_id=copy["id"])
        assert [q["id"] for q in latest["items"]] == expected
        print("MCP cross-page selection, title caret, merge, conflict copy and concurrent drag verified")


if __name__ == "__main__":
    asyncio.run(run(Path(os.environ["ARBOR_LIVE_QA"])))
