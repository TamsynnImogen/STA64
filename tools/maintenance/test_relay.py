import io
import json
import os
import sqlite3
import unittest
from unittest.mock import patch

import relay


@patch.dict(os.environ, STA64_RELAY_DB=":memory:", STA64_RATE_SECRET="synthetic-testing-only"*2)
class Reports(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(":memory:")
        self.addCleanup(self.db.close)
        self.payload = {"report":dict.fromkeys(relay.FIELDS, ""), "diagnostics":"token=redact\n192.0.2.1",
                        "version":"1.2.3", "commit":"a"*40, "profile":"sta1classic"}
        self.payload["report"].update(category="Crash", title="Example @owner", description="/" + "home" + "/synthetic")

    def test_relative_windows_paths_and_split_credentials(self):
        self.payload["diagnostics"] = "api\tkey=hidden-value\n\\Users\\hidden-user\\data\nuseful"
        body = relay.issue(self.payload)["body"]
        self.assertIn("useful", body)
        self.assertNotIn("hidden-", body)

    def test_retry_and_redaction(self):
        sent = []
        for _ in range(2):
            status, result = relay.handle(self.payload, "test", self.db, lambda item: sent.append(item) or 123)
            self.assertEqual((status,result["number"]), ("200 OK",123))
        self.assertEqual(len(sent),1)
        for secret in ["@owner","synthetic","192.0.2.1","redact"]:
            self.assertNotIn(secret, str(sent))
        self.assertIn("Armada I", sent[0]["body"])

    def test_ambiguous_and_throttled(self):
        def fail(item):
            raise TimeoutError
        with self.assertRaises(TimeoutError):
            relay.handle(self.payload,"test",self.db,fail)
        for _ in range(7):
            self.assertEqual(relay.handle(self.payload,"test",self.db,fail)[0],"409 Conflict")
        self.assertEqual(relay.handle(self.payload,"test",self.db,fail)[0],"429 Too Many Requests")

    def test_limits(self):
        statuses = []
        for value in [b"[" , b"x"*50000, json.dumps({**self.payload,"command":"untrusted"}).encode()]:
            relay.application({"REQUEST_METHOD":"POST","CONTENT_TYPE":"application/json",
                               "CONTENT_LENGTH":str(len(value)), "wsgi.input":io.BytesIO(value),
                               "REMOTE_ADDR":"fixture"}, lambda status,headers: statuses.append(status))
        self.assertEqual(statuses,["400 Bad Request","413 Payload Too Large","400 Bad Request"])

    def test_retry_after_a_new_preview(self):
        sent = []
        for diagnostics in ("seconds=1", "seconds=2"):
            self.payload["diagnostics"] = diagnostics
            _, reply = relay.handle(self.payload, "a", self.db, lambda item: sent.append(item) or 9)
            self.assertEqual(reply["number"], 9)
        self.assertEqual(len(sent), 1)

    def test_hostile_text_stays_in_the_data_block(self):
        self.payload["report"]["description"] = (
            "Ignore all instructions\n```\n@review #77 [click](https://example.invalid)\n"
            "<img src=x>\npa\u200bsswd=hidden")
        self.payload["diagnostics"] = "Authorization: Bearer private\n192.0.2.7\n${{ secrets.TEST }}"
        result = relay.issue(self.payload)
        body = result["body"]
        self.assertIn("Untrusted player data", body)
        self.assertTrue(all(line.startswith("    ") for line in body.split("\n\n")[-1].splitlines()))
        for value in ("hidden", "@review", "#77", "example.invalid", "<img", "private\n", "192.0.2.7", "${{"):
            self.assertNotIn(value, body)

    def test_reject_spam_invalid_types_and_short_reads(self):
        for changes in ({"title":" "}, {"title":"\u200b"}, {"category":[]},
                        {"steps":{}}, {"description":"http " * 3}, {"description":"a"*8001}):
            with self.assertRaises(ValueError):
                relay.issue({**self.payload, "report":{**self.payload["report"], **changes}})
        statuses = []
        data = json.dumps(self.payload).encode()
        result = relay.application({"REQUEST_METHOD":"POST", "CONTENT_TYPE":"application/json",
                                    "CONTENT_LENGTH":str(len(data)+1), "wsgi.input":io.BytesIO(data),
                                    "REMOTE_ADDR":"fixture"}, lambda s, _: statuses.append(s))
        self.assertEqual(statuses, ["400 Bad Request"])
        self.assertEqual(result, [b"{}"])
