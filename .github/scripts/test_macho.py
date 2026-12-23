import struct
import unittest

from macho import problems, read


def macho(cpu, minimum, library, signed):
    name = library.encode() + b"\0"
    name += b"\0" * (-len(name) % 8)
    commands = [struct.pack("<6I", 0x32, 24, 1, minimum, 0, 0),
                struct.pack("<6I", 0x0C, 24 + len(name), 24, 0, 0, 0) + name]
    if signed:
        commands.append(struct.pack("<4I", 0x1D, 16, 0, 0))
    body = b"".join(commands)
    return struct.pack("<8I", 0xFEEDFACF, cpu, 0, 2, len(commands), len(body), 0, 0) + body


class MachoTest(unittest.TestCase):
    def check(self, *args):
        return problems(read(macho(*args)), "aarch64-apple-darwin", "11.0")

    def test_配布できる実行ファイルには問題がない(self):
        self.assertEqual(self.check(0x0100000C, 11 << 16, "/usr/lib/libSystem.B.dylib", True), [])

    def test_版とライブラリと署名の違いを見つける(self):
        self.assertEqual(len(self.check(0x0100000C, 13 << 16, "/opt/homebrew/lib/a.dylib", False)), 3)

    def test_CPU_の違いを見つける(self):
        self.assertEqual(len(self.check(0x01000007, 11 << 16, "/usr/lib/libSystem.B.dylib", True)), 1)


if __name__ == "__main__":
    unittest.main()
