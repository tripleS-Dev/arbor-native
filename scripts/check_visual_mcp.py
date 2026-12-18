"""Exercise native proofs, vector lifecycle and portable revisions over stdio."""
import asyncio
import base64
import hashlib
import io
import json
import os
import sqlite3
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

from PIL import Image
from check_mcp import CLI, call, client

SVG = ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 65">'
       '<rect width="200" height="65" fill="#ff0000"/></svg>')
BLUE = SVG.replace("#ff0000", "#0000ff")


async def proof(s, tool, **args):
    r = await s.call_tool(tool, args)
    assert not r.isError, r.content[0].text
    meta = json.loads(r.content[0].text)
    assert len(r.content) == 2 and r.content[1].type == "image", str(meta)[:600]
    img = Image.open(io.BytesIO(base64.b64decode(r.content[1].data))).convert("RGB")
    assert list(img.size) == meta["image_pixels"]
    return meta, img


def colored(img, channel):
    from PIL import ImageChops
    return ImageChops.subtract(img.split()[channel], img.split()[1]).point(lambda x: 255 if x > 128 else 0).getbbox()


def media_count(folder):
    with sqlite3.connect(folder / "arbor.sqlite3") as db:
        return db.execute("select count(*) from media").fetchone()[0]


def load(folder, source):
    return json.loads(subprocess.check_output(
        [CLI, "import", source], env=dict(os.environ, ARBOR_NATIVE_DATA=str(folder))))


async def run(folder):
    async with client(folder) as s, client(folder, read=True) as ro:
        assert (await call(s, "get_editor_state"))["active"] is None
        doc = await call(s, "create_document", title="그래프 확인")
        key = dict(document_id=doc["id"])
        initial = await call(s, "get_document", **key)
        q = initial["items"][0]["id"]
        one = dict(**key, question_id=q)
        rev = doc["revision"]
        assert (await call(ro, "get_ocr_data", **one))["ocr"] is None
        assert (await call(ro, "validate_document", **key))["validation"]["errors"]
        edits = dict(questions=[dict(id=q, text="함수 🌱 $f(x)=x^2$ 의 그래프")],
                     figures=[dict(action="insert", question_id=q, svg=SVG,
                                   width_percent=40, align="left", caption="그래프")])
        meta, img = await proof(ro, "preview_edit", **one, revision=rev, edit=edits)
        assert meta["validation"]["printable"] and colored(img, 0)
        assert media_count(folder) == 0 and (await call(s, "get_document", **key)) == initial
        assert (await ro.call_tool("insert_figure", dict(**one, revision=rev, svg=SVG))).isError
        for bad in [SVG.replace("rect", "script"), SVG.replace("#ff0000", "url(https://example.invalid)"),
                    SVG.replace("rect", "image"), SVG.replace("viewBox", "onclick")]:
            result = await s.call_tool("edit_document", dict(**key, revision=rev,
                figures=edits["figures"] + [dict(action="insert", question_id=q, svg=bad)]))
            assert result.isError
        assert media_count(folder) == 0 and (await call(s, "get_document", **key)) == initial
        saved = await call(s, "edit_document", **key, revision=rev, **edits)
        first = saved["revision"]
        assert first == rev + 1 and media_count(folder) == 1
        source = saved["figures"][0]["source"]
        assert source == "editor-" + hashlib.sha256(SVG.encode()).hexdigest() + ".svg"
        assert (await s.call_tool("delete_figure", dict(**one, source=source, revision=rev))).isError
        actual, view = await proof(ro, "render_question", **one)
        assert img.tobytes() == view.tobytes()
        assert (await call(s, "get_layout", **key))["layout"]["pages"][0]["slots"][0]["question_id"] == q
        assert (await s.call_tool("render_page", dict(**key, page=999))).isError
        page, full = await proof(s, "render_page", **key, page=actual["page"], width=900)
        assert full.width == 900 and colored(full, 0)
        svg, _ = await proof(s, "get_figure", **one, source=source)
        assert svg["svg"] == SVG
        chunk = await call(s, "get_figure", **one, source=source, view="code", offset=3, limit=11)
        assert chunk["svg"] == SVG[3:14] and chunk["code_range"]["more"]
        for find in ("200", "not-present"):
            assert (await s.call_tool("edit_figure", dict(**one, revision=first, source=source,
                replacements=[dict(find=find, replace="invalid")]))).isError
        assert media_count(folder) == 1
        updated = await call(s, "edit_figure", **one, revision=first, source=source,
                             replacements=[dict(find="#ff0000", replace="#0000ff")])
        new = updated["figures"][0]["source"]
        assert new != source
        moved = await call(s, "set_figure_layout", **one, revision=updated["revision"],
                           source=new, width_percent=22, align="right", at=0)
        _, right = await proof(s, "render_question", **one)
        a, b = colored(view, 0), colored(right, 2)
        assert a and b and b[0] > a[2] and b[2]-b[0] < a[2]-a[0] and b[1] < a[1], (a,b)
        duplicate = await call(s, "insert_figure", **one, revision=moved["revision"], svg=BLUE)
        assert (await s.call_tool("delete_figure", dict(**one, revision=duplicate["revision"], source=new))).isError
        links = await call(s, "list_figures", **one)
        assert links["total"] == 2 and links["items"][1]["occurrence"] == 2
        rev = duplicate["revision"]
        for n in (2,1):
            rev = (await call(s, "delete_figure", **one, revision=rev, source=new, occurrence=n))["revision"]
        assert (await call(s, "list_figures", **one))["total"] == 0
        broken = dict(questions=[dict(id=q, text="수식 $x\n![그림](figure_999.png)\n"+"줄\n"*160)])
        diag, _ = await proof(ro, "preview_edit", **one, revision=rev, edit=broken)
        kinds = {it["kind"] for it in diag["validation"]["issues"]}
        assert {"math_delimiter", "figure", "overflow"} <= kinds, kinds
        for fmt in ("arbor", "hybrid"):
            saved = await call(s, "export_document", **key, revision=rev, format=fmt)
            path = Path(saved["path"])
            if fmt == "arbor":
                with zipfile.ZipFile(path) as z:
                    names = ["editor/history-v1.jsonl", "editor/media/" + source, "editor/media/" + new]
                    hashes = json.loads(z.read("manifest.json"))["sha256"]
                    for name in names:
                        assert hashlib.sha256(z.read(name)).hexdigest() == hashes[name]
            target = folder / ("second-" + fmt)
            opened = load(target, path)
            async with client(target) as other:
                other_key = dict(document_id=opened["id"])
                for version, code in [(first, SVG), (moved["revision"], BLUE)]:
                    opened = await call(other, "restore_revision", **other_key,
                                        revision=opened["revision"], target=version)
                    links = (await call(other, "list_figures", **other_key))["items"]
                    assert len(links) == 1 and links[0]["layout"]["align"] == ("left" if code == SVG else "right")
                    picture = await call(other, "get_figure", **other_key, question_id=q,
                                         source=links[0]["source"], view="code")
                    assert picture["svg"] == code
                    _, image = await proof(other, "render_question", **other_key, question_id=q)
                    assert colored(image, 0 if code == SVG else 2)
        print("Native visual MCP: preview isolation, SVG rendering, placement, errors and both archive restores passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="arbor-visual-") as tmp:
        asyncio.run(run(Path(tmp)))
