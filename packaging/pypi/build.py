"""Makes the packages for PyPI out of the archives of a release: one wheel for each system, with the program in it.

    python packaging/pypi/build.py 0.1.0 <folder with the archives and SHA256SUMS> <folder for the wheels>

A wheel can carry programs, which pip and uv put where Python's own commands are. So there is no Python code in it.
It needs nothing but Python, and gives the same bytes for the same archives.
"""

import base64
import hashlib
import re
import sys
import tarfile
import zipfile
from pathlib import Path

HERE = Path(__file__).parent

# The oldest system each build runs on, as docs/install.md says it.
SYSTEMS = {
    "linux-x64.tar.gz": "manylinux_2_35_x86_64",
    "linux-arm64.tar.gz": "manylinux_2_35_aarch64",
    "macos-x64.tar.gz": "macosx_11_0_x86_64",
    "macos-arm64.tar.gz": "macosx_11_0_arm64",
    "windows-x64.zip": "win_amd64",
}
PROGRAMS = {"speakmux", "speakmux.exe", "speakmuxw.exe"}
LICENCES = {"LICENSE", "THIRD-PARTY-LICENCES.txt"}

METADATA = """\
Metadata-Version: 2.4
Name: speakmux
Version: {version}
Summary: Self-hosted, OpenAI-compatible gateway for speech-to-text and text-to-speech, with fallback between services.
License-Expression: Apache-2.0
License-File: LICENSE
License-File: THIRD-PARTY-LICENCES.txt
Keywords: speech-to-text,text-to-speech,stt,tts,openai,whisper,gateway,self-hosted
Classifier: Development Status :: 4 - Beta
Classifier: Environment :: Console
Classifier: Intended Audience :: Developers
Classifier: Operating System :: MacOS
Classifier: Operating System :: Microsoft :: Windows
Classifier: Operating System :: POSIX :: Linux
Classifier: Programming Language :: Rust
Classifier: Topic :: Multimedia :: Sound/Audio :: Speech
Requires-Python: >=3.8
Project-URL: Homepage, https://speakmux.com/
Project-URL: Documentation, https://speakmux.com/docs/
Project-URL: Source, https://github.com/parekh-akhil/speakmux
Project-URL: Issues, https://github.com/parekh-akhil/speakmux/issues
Project-URL: Changelog, https://github.com/parekh-akhil/speakmux/blob/main/CHANGELOG.md
Description-Content-Type: text/markdown

{readme}"""

WHEEL = """\
Wheel-Version: 1.0
Generator: speakmux-packaging
Root-Is-Purelib: false
Tag: py3-none-{system}
"""


def checked(archive: Path, sums: dict[str, str]) -> Path:
    """The archive, when it is the file of the release."""
    if hashlib.sha256(archive.read_bytes()).hexdigest() != sums.get(archive.name):
        raise SystemExit(f"{archive.name} is not the file of the release: its checksum is another one")
    return archive


def contents(archive: Path) -> dict[str, bytes]:
    """The files of an archive by name. All are in one folder."""
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as file:
            return {Path(i.filename).name: file.read(i) for i in file.infolist() if not i.is_dir()}
    with tarfile.open(archive) as file:
        return {Path(m.name).name: file.extractfile(m).read() for m in file.getmembers() if m.isfile()}


def wheel(version: str, system: str, files: dict[str, bytes], out: Path) -> Path:
    info = f"speakmux-{version}.dist-info"
    programs = sorted(PROGRAMS & files.keys())
    wanted = 2 if system.startswith("win") else 1
    if len(programs) != wanted or not LICENCES <= files.keys():
        raise SystemExit(f"the archive for {system} has other files: {sorted(files)}")
    readme = (HERE / "README.md").read_text(encoding="utf-8")
    entries = {
        **{f"speakmux-{version}.data/scripts/{name}": files[name] for name in programs},
        **{f"{info}/licenses/{name}": files[name] for name in sorted(LICENCES)},
        f"{info}/METADATA": METADATA.format(version=version, readme=readme).encode(),
        f"{info}/WHEEL": WHEEL.format(system=system).encode(),
    }
    record = f"{info}/RECORD"
    lines = []
    for name, data in entries.items():
        digest = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()
        lines.append(f"{name},sha256={digest},{len(data)}\n")
    entries[record] = "".join([*lines, f"{record},,\n"]).encode()

    path = out / f"speakmux-{version}-py3-none-{system}.whl"
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as file:
        for name, data in entries.items():
            entry = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            entry.create_system = 3  # Unix, so that the next line is read as its permissions
            entry.external_attr = (0o100755 if ".data/scripts/" in name else 0o100644) << 16
            file.writestr(entry, data)
    return path


def main() -> None:
    version, source, out = sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3])
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise SystemExit(f"{version} is not a version such as 0.1.0. Versions with a - are not made for PyPI")
    lines = (source / "SHA256SUMS").read_text().splitlines()
    sums = {name.lstrip("*"): digest for digest, name in (line.split() for line in lines)}
    out.mkdir(parents=True, exist_ok=True)
    for ending, system in SYSTEMS.items():
        archive = checked(source / f"speakmux-{ending}", sums)
        path = wheel(version, system, contents(archive), out)
        print(f"{path.name}, {path.stat().st_size / 1e6:.1f} MB")


if __name__ == "__main__":
    main()
