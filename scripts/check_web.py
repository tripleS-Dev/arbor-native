"""Cross-read actual files through the existing editor's Python codecs.

Development-only. No HTTP server, browser or user library is opened. Run from
arbor-native using the original project's test venv and a built arbor-cli.exe.
"""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

from pypdf import PdfReader

HERE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(HERE.parent))
CLI = Path(sys.argv[1] if len(sys.argv) > 1 else
           HERE / ".build/target/release/arbor-cli.exe").resolve(strict=True)


def run(root):
    os.environ["ARBOR_EDITOR_DATA"] = str(root / "web")
    os.environ["ARBOR_NATIVE_DATA"] = str(root / "native")
    from app import storage
    storage.TMP = root / "tmp"
    storage.TMP.mkdir()
    from app import library, exporting
    from app.edits import Edit, Ref
    storage.initialize()

    def invoke(*args):
        output = subprocess.check_output([CLI, *args], encoding="utf-8", cwd=HERE)
        return [json.loads(record) for record in output.splitlines()]

    examples = sorted((HERE.parent / "examples").glob("*.ARBOR"))
    inputs = {file.read_bytes()[:2]: file for file in examples}
    assert len(inputs) == 2
    before = {src: hashlib.sha256(src.read_bytes()).hexdigest() for src in examples}
    assert all(item["ok"] and item["questions"] == 12 for item in invoke("check", *examples))
    for index, src in enumerate(inputs.values(), 1):
        original = library.import_file(src)
        title = f"호환성 확인 {index}"
        q = original["regions"][0]
        text = "비교해 보세요. " + q["text"]
        patch = Edit(title=title, questions=[dict(id=q["id"], text=text, score=5,
                      note="교사용 메모 · PDF에 출력하지 않음", reviewed=True)])
        library.save_document(original["id"], original["revision"], patch)
        changed = library.get_document(original["id"])
        web = root / f"웹 편집본 {index}.ARBOR"
        exporting.project_zip(Ref(id=changed["id"], revision=changed["revision"]), web)
        outputs = [root / f"네이티브 {index}{ext}" for ext in (".ARBOR", ".arbor.pdf", ".pdf")]
        for target in outputs:
            (result,) = invoke("export", web, target)
            assert hashlib.sha256(target.read_bytes()).hexdigest() == result["sha256"]
        for target in outputs[:2]:
            native = library.import_file(target)
            assert native["title"] == title and native["revision"] == changed["revision"]
            assert len(native["regions"]) == 12
            for key in ("id", "text", "editor", "box_structure", "page_id"):
                assert [e[key] for e in native["regions"]] == [e[key] for e in changed["regions"]], key
            assert native["regions"][0]["editor"]["reviewed"] is True
            assert native["regions"][0]["editor"]["score"] == 5
            assert native["regions"][0]["text"] == text
            history = library.history(native["id"], region_id=q["id"])
            assert history["items"]
            (checked,) = invoke("check", target)
            assert checked["ok"] and checked["revision"] == changed["revision"]
        with zipfile.ZipFile(web) as old, zipfile.ZipFile(outputs[0]) as new:
            assert "final.pdf" not in new.namelist()
            assert all(old.read(k) == new.read(k) for k in old.namelist()
                       if k not in {"project.json", "manifest.json"})
        ordinary = PdfReader(outputs[2])
        assert not ordinary.attachments and len(ordinary.pages) == 3
        plain = "\n".join(page.extract_text() for page in ordinary.pages)
        assert "교사용" not in plain and "비교" in plain
        for page in ordinary.pages:
            assert abs(float(page.mediabox.width) - 595.28) < 0.1
            assert abs(float(page.mediabox.height) - 841.89) < 0.1
        print(f"Original {original['kind']} -> web edit -> native ZIP, PDF v2, plain A4 -> original reader OK")
    for src, sha in before.items():
        assert hashlib.sha256(src.read_bytes()).hexdigest() == sha
    if len(sys.argv) > 2:
        files = Path(sys.argv[2]).resolve(strict=True) / "저장 테스트"
        saved = [library.import_file(files / name) for name in
                 ("편집 결과.ARBOR", "검증용 사본.arbor.pdf")]
        for doc in saved:
            q = doc["regions"][0]
            assert q["text"].startswith("새로운 본문 ") and "![그림](editor-" in q["text"]
            history = library.history(doc["id"], region_id=q["id"])
            assert history["items"]
            again = root / f"다시 저장 {doc['id']}.ARBOR"
            web_edit = library.save_document(doc["id"], doc["revision"], Edit(title="웹에서 바꾼 제목"))
            exporting.project_zip(Ref(id=doc["id"], revision=web_edit["revision"]), again)
            (verified,) = invoke("check", again)
            assert verified["ok"] and verified["questions"] == 12 and verified["title"] == "웹에서 바꾼 제목"
            with zipfile.ZipFile(again) as z:
                assert any(k.startswith("editor/media/editor-") and k.endswith(".png") for k in z.namelist())
                log = z.read("editor/history-v1.jsonl").splitlines()
                assert len(log) > 2
            exported = root / f"네이티브 재저장 {doc['id']}.ARBOR"
            invoke("export", again, exported)
            with zipfile.ZipFile(exported) as z:
                renewed = z.read("editor/history-v1.jsonl").splitlines()
                assert renewed[1:-1] == log[1:]
                assert json.loads(renewed[-1])["event"]["revision"] == web_edit["revision"]
        assert saved[0]["regions"][0]["text"] == saved[1]["regions"][0]["text"]
        plain = PdfReader(files / "학생 배포용.pdf")
        assert not plain.attachments and len(plain.pages) == 3
        print("Native window typed text and pasted PNG -> both ARBOR formats -> old web save -> native reload OK")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="arbor-roundtrip-") as sandbox:
        run(Path(sandbox))
