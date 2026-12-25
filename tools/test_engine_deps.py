"""Regression cases for the Cargo dependency boundary in ADR 0018."""

import unittest

from engine_deps import audit


def graph(shell=False):
    names = {"game": "sta64", "tools": "sta_tools", "sim": "sta_sim",
             "lib": "helper", "ecs": "bevy_ecs", "app": "bevy"}
    edges = {"game": ["app", "sim"], "app": ["ecs"], "sim": ["lib"],
             "tools": ["app"] if shell else [], "ecs": [], "lib": []}
    return {
        "workspace_members": ["game", "tools", "sim"],
        "packages": [{"id": key, "name": name} for key, name in names.items()],
        "resolve": {"nodes": [
            {"id": key, "dependencies": deps, "features": ["shell"] if shell and key == "tools" else []}
            for key, deps in edges.items()
        ]},
    }


class EngineDeps(unittest.TestCase):
    def test_client_and_optional_shell_may_reach_bevy(self):
        packages = ["bevy", "bevy_ecs"]
        self.assertEqual(audit(graph()), ({"sta64": packages}, []))
        self.assertEqual(audit(graph(True)), ({"sta64": packages, "sta_tools": packages}, []))

    def test_the_clients_own_crates_may_reach_bevy(self):
        data = graph()
        for name in ("sta64_render", "sta64_shared", "sta64_ui"):
            data["packages"].append({"id": name, "name": name})
            data["workspace_members"].append(name)
            data["resolve"]["nodes"].append({"id": name, "dependencies": ["app"], "features": []})
        packages = ["bevy", "bevy_ecs"]
        self.assertEqual(audit(data), ({"sta64": packages, "sta64_render": packages, "sta64_shared": packages, "sta64_ui": packages}, []))

    def test_indirect_ecs_and_headless_tool_leaks_show_the_path(self):
        data = graph()
        for node in data["resolve"]["nodes"]:
            if node["id"] in ("lib", "tools"):
                node["dependencies"].append("ecs")
        self.assertEqual(audit(data)[1], ["sta_sim -> helper -> bevy_ecs", "sta_tools -> bevy_ecs"])


if __name__ == "__main__":
    unittest.main()
