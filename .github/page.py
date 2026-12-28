"""A page with one release on this computer, as GitHub shows it: python page.py <folder> <version> <port>"""
import functools
import http.server
import sys

folder, version, port = sys.argv[1], sys.argv[2], int(sys.argv[3])


class Page(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/releases/latest":
            self.send_response(302)
            self.send_header("Location", f"http://127.0.0.1:{port}/releases/tag/v{version}")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        self.path = self.path.removeprefix(f"/releases/download/v{version}")
        super().do_GET()


handler = functools.partial(Page, directory=folder)
http.server.ThreadingHTTPServer(("127.0.0.1", port), handler).serve_forever()
