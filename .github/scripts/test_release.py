import unittest
from release import ASSETS, changed, decide, release_number


class ReleaseTest(unittest.TestCase):
    def setUp(self):
        self.digests = {name: "sha256:" + "0" * 64 for names in ASSETS.values() for name in names}

    def rebuild(self, paths):
        return {part for part, reuse in decide(paths, self.digests).items() if not reuse}

    def test_only_changed_components(self):
        self.assertEqual(self.rebuild(["project/core/owldex/src/guide.rs"]), {"core"})
        self.assertEqual(self.rebuild([".github/workflows/core-build.yml"]), {"core"})
        self.assertEqual(self.rebuild(["project/plugins/diagram/d2doc/look.go"]), {"diagram"})
        self.assertEqual(self.rebuild(["project/plugins/events/src/lib.rs"]), {"events"})
        self.assertEqual(self.rebuild(["docs/specs/index.adoc", "project/claude-code/.mcp.json"]), set())

    def test_shared_inputs(self):
        for path in ("project/plugins/wit/plugin.wit", "project/plugins/shared/node_scope.rs", ".mise.toml", "project/core/about.hbs",
                     ".github/workflows/release.yml", ".github/scripts/release.py"):
            self.assertEqual(self.rebuild([path]), set(ASSETS))

    def test_missing_asset(self):
        del self.digests["pdf-licenses.txt"]
        self.assertEqual(self.rebuild([]), {"pdf"})
        self.assertEqual(set(decide([], {}).values()), {False})

    def test_release_number(self):
        self.assertEqual(release_number("v0.10.2"), (0, 10, 2))
        for tag in ("v1.0", "v01.0.0", "v1.0.0-rc1"):
            with self.assertRaises(ValueError):
                release_number(tag)


if __name__ == "__main__":
    unittest.main()
