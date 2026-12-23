"""配布する macOS の実行ファイルの、動く最低の版、読み込むライブラリ、署名を確かめる。"""
import struct
import sys

CPU = {"x86_64-apple-darwin": 0x01000007, "aarch64-apple-darwin": 0x0100000C}
LOAD_DYLIB, CODE_SIGNATURE, MIN_VERSION, BUILD_VERSION = 0x0C, 0x1D, 0x24, 0x32


def read(data):
    """64 ビットの Mach-O のロードコマンドを読む。"""
    magic, cpu, _, _, count = struct.unpack_from("<5I", data)
    if magic != 0xFEEDFACF:
        raise ValueError("64 ビットの Mach-O ではない")
    found = {"cpu": cpu, "libraries": [], "signed": False, "minimum": None}
    offset = 32
    for _ in range(count):
        command, size = struct.unpack_from("<2I", data, offset)
        # 弱い参照と再輸出も、上位のビットを除けば読み込みのコマンドになる。
        if command & 0x7FFFFFFF in (LOAD_DYLIB, 0x18, 0x1F):
            start = offset + struct.unpack_from("<I", data, offset + 8)[0]
            found["libraries"].append(data[start:offset + size].split(b"\0")[0].decode())
        elif command == CODE_SIGNATURE:
            found["signed"] = True
        elif command in (MIN_VERSION, BUILD_VERSION):
            value = struct.unpack_from("<I", data, offset + (12 if command == BUILD_VERSION else 8))[0]
            found["minimum"] = f"{value >> 16}.{value >> 8 & 255}"
        offset += size
    return found


def problems(found, target, minimum):
    result = []
    if found["cpu"] != CPU[target]:
        result.append(f"CPU が {target} と違う")
    if found["minimum"] != minimum:
        result.append(f"動く最低の版が {found['minimum']} で、{minimum} と違う")
    for library in found["libraries"]:
        if not library.startswith(("/usr/lib/", "/System/Library/Frameworks/")):
            result.append(f"macOS に標準で入っていないライブラリを読み込む: {library}")
    # Apple シリコンの macOS は、署名のない実行ファイルを起動しない。
    if target.startswith("aarch64") and not found["signed"]:
        result.append("署名がない")
    return result


if __name__ == "__main__":
    path, target, minimum = sys.argv[1:]
    with open(path, "rb") as file:
        found = read(file.read())
    print(found)
    errors = problems(found, target, minimum)
    for error in errors:
        print(error, file=sys.stderr)
    sys.exit(bool(errors))
