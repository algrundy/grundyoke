#!/usr/bin/env python3
"""Stage a signed Vextract release and verify citations through CLI and MCP."""

import argparse
import json
import os
import re
import runpy
import subprocess
import tempfile
from pathlib import Path

Client = runpy.run_path(str(Path(__file__).resolve().parents[1] / "vact-csv-to-json/mcp_client.py"))["Client"]
TOOL = "vextract_document-text"


def pdf_fixture():
    """Three physical pages, including a page with no text, as in Sact's Vextract proof."""
    objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [4 0 R 6 0 R 8 0 R] /Count 3 >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    ]
    for stream in ["BT /F1 12 Tf 72 720 Td (First page) Tj ET", "72 72 100 100 re f",
                   "BT /F1 12 Tf 72 720 Td (Third page) Tj ET"]:
        content = len(objects) + 2
        objects.extend([
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] "
            f"/Resources << /Font << /F1 3 0 R >> >> /Contents {content} 0 R >>",
            f"<< /Length {len(stream)} >>\nstream\n{stream}\nendstream",
        ])
    data = bytearray(b"%PDF-1.4\n")
    offsets = []
    for index, obj in enumerate(objects, 1):
        offsets.append(len(data))
        data.extend(f"{index} 0 obj\n{obj}\nendobj\n".encode())
    xref = len(data)
    data.extend(f"xref\n0 {len(objects) + 1}\n0000000000 65535 f \n".encode())
    for offset in offsets:
        data.extend(f"{offset:010} 00000 n \n".encode())
    data.extend(f"trailer\n<< /Size {len(objects) + 1} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode())
    return bytes(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("grundyoke", type=Path)
    parser.add_argument("state", type=Path, help="Fresh state directory for the workflow test")
    parser.add_argument("releases", type=Path)
    parser.add_argument("keyring", type=Path)
    parser.add_argument("version")
    parser.add_argument("--invoice", type=Path, required=True, help="Vextract's HTML invoice fixture")
    parser.add_argument("--public-pdf", type=Path, help="Optional 2022 C.H. Robinson annual report")
    parser.add_argument("--duckdb-library-dir", type=Path, help="Directory containing the linked DuckDB library")
    args = parser.parse_args()
    base = [str(args.grundyoke.resolve()), "--state", str(args.state.resolve())]
    if args.duckdb_library_dir:
        for variable in ["DYLD_LIBRARY_PATH", "LD_LIBRARY_PATH"]:
            paths = [str(args.duckdb_library_dir.resolve()), os.environ.get(variable, "")]
            os.environ[variable] = os.pathsep.join(filter(None, paths))

    def cli(*command, raw=False):
        result = subprocess.run([*base, *map(str, command)], capture_output=True, timeout=120)
        assert result.returncode == 0, result.stderr.decode(errors="replace")
        return result.stdout if raw else json.loads(result.stdout)

    def retain(path):
        return cli("artifact", "add", path)["digest"]

    added = cli("source", "add", "vextract", "--dir", args.releases.resolve(), "--keyring", args.keyring)
    synced = cli("source", "sync", "vextract")
    release = f"vextract.document-text@{args.version}"
    assert release in synced["staged"], synced
    approved = cli("source", "approve", "vextract", "--release", release)

    with tempfile.TemporaryDirectory() as work, tempfile.TemporaryFile(mode="w+") as stderr:
        work = Path(work)
        document = work / "document.json"
        document.write_text('{"version":1,"pages":[{"page":1,"status":"text","text":"Aé𐐷Z"}]}')
        read = cli("call", "artifact_read", json.dumps(dict(digest=retain(document), page=1, offset=1, length=2)))
        window = read["output"]["result"]
        assert (window["text"], window["next_offset"], window["citation"]) == ("é𐐷", 3, None), window

        other = work / "second.html"
        other.write_bytes(args.invoice.read_bytes() + b"\n<!-- a second retained original -->\n")
        pdf = work / "three-pages.pdf"
        pdf.write_bytes(pdf_fixture())
        html_digests = [retain(args.invoice), retain(other)]
        pdf_digest = retain(pdf)
        public_digest = retain(args.public_pdf) if args.public_pdf else None

        client = Client([*base, "mcp"], stderr)
        try:
            initialized = client.request("initialize", {
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "document-retrieval-check", "version": "1"},
            })
            assert "result" in initialized, initialized
            client.send("notifications/initialized", notify=True)
            tools = client.request("tools/list")["result"]["tools"]
            assert {TOOL, "artifact_read"} <= {tool["name"] for tool in tools}

            def invoke(tool, *, fails=False, **arguments):
                reply = client.request("tools/call", {"name": tool, "arguments": arguments})["result"]
                assert bool(reply.get("isError")) == fails, reply
                return reply["content"][0]["text"] if fails else reply["structuredContent"]

            def extract(source, contract):
                result = invoke(TOOL, input=source, contract=contract)
                output, = result["receipt"]["outputs"]
                assert output["contract"] == "document-text-v1", result
                return dict(digest=output["digest"], extraction_attempt_id=result["attempt_id"])

            def quote(reference, page=1, offset=0, length=4096, fails=False):
                return invoke("artifact_read", **reference, page=page, offset=offset, length=length, fails=fails)

            html = [extract(source, "document.html") for source in html_digests]
            assert html_digests[0] != html_digests[1] and html[0]["digest"] == html[1]["digest"], html
            html_reads = [quote(reference) for reference in html]
            for source, read_back in zip(html_digests, html_reads):
                result = read_back["result"]
                assert "Amount: 12345" in result["text"] and result["citation"]["source_digest"] == source, result

            extracted_pdf = extract(pdf_digest, "document.pdf")
            blank = quote(extracted_pdf, page=2)["result"]
            assert blank["status"] == "no_text" and blank["text"] == "", blank
            third = quote(extracted_pdf, page=3)
            assert third["result"]["text"] == "Third page", third
            assert third["result"]["citation"]["source_digest"] == pdf_digest, third
            assert "no page" in quote(extracted_pdf, page=4, fails=True)
            assert "length must be" in quote(extracted_pdf, length=4097, fails=True)
            assert "did not emit" in quote({**extracted_pdf, "extraction_attempt_id": html[0]["extraction_attempt_id"]}, fails=True)
            assert "invalid document-text-v1" in quote(dict(digest=html_digests[0]), fails=True)

            public = None
            if public_digest:
                public = extract(public_digest, "document.pdf")
                passage = quote(public, page=2)
                assert passage["result"]["citation"]["source_digest"] == public_digest, passage
                assert passage["result"]["text"], passage
        finally:
            assert client.close() == 0
            stderr.seek(0)
            log = stderr.read()

    run_id = int(re.search(r"Grundyoke run (\d+)", log)[1])
    receipt = cli("observe", "run_inspect", json.dumps({"run": run_id}))
    third_attempt = next(attempt for attempt in receipt["attempts"] if attempt["attempt_id"] == third["attempt_id"])
    assert any(reference["kind"] == "text_location" for reference in third_attempt["references"]), third_attempt
    assert cli("artifact", "get", pdf_digest, raw=True) == pdf_fixture()
    print(json.dumps(dict(source_runs=[row["run_id"] for row in [added, synced, approved]],
                          unicode_run=read["run_id"], mcp_run=run_id, html=html, pdf=extracted_pdf,
                          html_reads=[row["attempt_id"] for row in html_reads],
                          third_page_read=third["attempt_id"], public_pdf=public), indent=2))


if __name__ == "__main__":
    main()
