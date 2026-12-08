import unittest
from unittest.mock import patch

from ci import PLUGINS, changed_paths, select, wasm_keys


class CiTest(unittest.TestCase):
    def test_docs_only(self):
        result = select(["docs/specs/index.adoc", "README.md", "CLAUDE.md"])
        self.assertEqual(result, {"core": False, "launcher": False,
                                  "plugins": [], "integration": False})

    def test_core_only(self):
        result = select(["project/core/owldex/src/main.rs"])
        self.assertTrue(result["core"])
        self.assertTrue(result["integration"])
        self.assertFalse(result["launcher"])
        self.assertEqual(result["plugins"], [])

    def test_distribution_build_only(self):
        result = select([".github/workflows/core-build.yml"])
        self.assertEqual(result, {"core": True, "launcher": False,
                                  "plugins": [], "integration": True})

    def test_plugin_only(self):
        for part in PLUGINS:
            result = select([f"project/plugins/{part}/src/lib.rs"])
            self.assertFalse(result["core"])
            self.assertTrue(result["integration"])
            self.assertEqual(result["plugins"], [part])

    def test_launcher_only(self):
        result = select(["project/claude-code/bin/owldex"])
        self.assertTrue(result["launcher"])
        self.assertFalse(result["core"])
        self.assertFalse(result["integration"])

    def test_common_or_unknown(self):
        for path in (".mise.toml", ".gitattributes", "project/plugins/wit/plugin.wit",
                     ".github/workflows/ci.yml", ".github/scripts/ci.py", "new-build-tool"):
            result = select([path])
            self.assertTrue(result["core"])
            self.assertTrue(result["launcher"])
            self.assertTrue(result["integration"])
            self.assertEqual(result["plugins"], list(PLUGINS))

    def test_no_successful_base(self):
        self.assertEqual(select(changed_paths(None))["plugins"], list(PLUGINS))

    def test_wasm_keys(self):
        def keys(core=b"a", plan=b"a", wit=b"a", docs=b"a"):
            entries = [
                b"100644 blob " + core + b"\tproject/core/a",
                b"100644 blob " + plan + b"\tproject/plugins/plan/a",
                b"100644 blob " + wit + b"\tproject/plugins/wit/plugin.wit",
                b"100644 blob " + docs + b"\tdocs/specs/index.adoc",
            ]
            with patch("ci.git", return_value=b"\0".join(entries) + b"\0"):
                return wasm_keys()

        original = keys()
        self.assertEqual(original, keys(core=b"b", docs=b"b"))
        self.assertEqual({p for p in PLUGINS if original[p] != keys(plan=b"b")[p]}, {"plan"})
        self.assertTrue(all(original[p] != keys(wit=b"b")[p] for p in PLUGINS))


if __name__ == "__main__":
    unittest.main()
