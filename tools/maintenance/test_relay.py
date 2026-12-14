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
