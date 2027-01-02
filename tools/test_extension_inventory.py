"""The compatibility report keeps static leads separate from graded behaviour."""
import unittest

import extension_inventory as inventory


class ExtensionInventoryTests(unittest.TestCase):
    def test_host_attribution_preserves_distinct_evidence_scopes(self):
        hooks = {"one": {"Profiles": "FO3 Roots"}, "two": {"Profiles": "FO4 Evolution"}}
        scopes = inventory.host_profiles(hooks, [{"id": "module"}])
        self.assertEqual(scopes["Roots"]["hook_rows"], ["one"])
        self.assertEqual(scopes["Evolution"]["hook_rows"], ["two"])
        self.assertIsNone(scopes["Evolution"]["key_grade_column"])
        self.assertEqual(scopes["A2FO"]["extension_rows"], ["module"])
        self.assertEqual(scopes["Roots"]["extension_rows"], [])

    def test_mounted_release_keeps_its_reserved_and_observed_profiles(self):
        mounts = {row["release"]: row for row in inventory.release_mounts()}
        early = mounts["Fleet Ops 3.0.5a"]
        self.assertEqual(early["reserved_profile"], "fo3")
        self.assertEqual(early["observed_profile"], "fo3")
        self.assertEqual(early["detection"], "HostReleaseTitle")
        self.assertIsNone(early["packages_version"])
        self.assertEqual(mounts["Fleet Ops 3.2.7"]["detection"], "PackagesIni")

    def test_names_can_cross_areas_without_creating_behaviour_rows(self):
        operations = [{"Area": area, "Named operation": "same"} for area in ("ui", "sprites")]
        index = inventory.subsystem_index({"render": {"Area": "ui"}}, operations)
        self.assertEqual(index["ui"]["rows"], ["render"])
        self.assertEqual(index["sprites"]["rows"], [])
        self.assertEqual(index["sprites"]["named_operations"], ["same"])
        with self.assertRaises(ValueError):
            inventory.subsystem_index({}, operations + operations)


if __name__ == "__main__":
    unittest.main()
