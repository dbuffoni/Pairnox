#!/usr/bin/env python3
"""A fake Anthropic Messages API for pictures and demos: answers the AI
helpers (search, multi-rename) with fixed, sensible forms, so the pictures
show a filled form without a key or network.

    scripts/fake-ai.py PORT      # then PNXR_AI_URL=http://127.0.0.1:PORT ANTHROPIC_API_KEY=x
"""
import json, sys
from http.server import BaseHTTPRequestHandler, HTTPServer

SEARCH = {"explanation": "Pictures from this summer, larger than 200 KiB.", "name": "*.png;*.jpg", "name_regex": False,
          "content": "", "content_regex": False, "size_from": "200k", "size_to": "", "newer": "", "older": "",
          "subfolders": True, "case": False, "archives": False}
RENAME = {"explanation": "Date first, then the old name in lower case.", "template": "{date}_{name lower}.{ext}"}

class H(BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("content-length", 0))).decode("utf-8", "replace")
        answer = RENAME if "template" in body else SEARCH
        reply = {"id": "msg_1", "type": "message", "role": "assistant", "model": "claude-opus-5-5",
                 "stop_reason": "end_turn", "content": [{"type": "text", "text": json.dumps(answer)}]}
        data = json.dumps(reply).encode()
        self.send_response(200); self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(data))); self.end_headers(); self.wfile.write(data)
    def log_message(self, *a): pass

HTTPServer(("127.0.0.1", int(sys.argv[1])), H).serve_forever()
