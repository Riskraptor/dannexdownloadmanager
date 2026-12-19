"""The package managers' files for a published release of Dannex Download Manager: a winget
manifest, a Scoop manifest and a Chocolatey package.

    python tools/release/packages.py 2.5.0
    python tools/release/packages.py 2.5.0 --sums target/dist/SHA256SUMS.txt --date 2026-12-20
    python tools/release/packages.py test

Writes them into target/packages/ (--out) and sends nothing anywhere: handing them in is the
maintainer's (PUBLISHING.md, "Package managers"). The version, each file's address and its
SHA-256 come from the release itself: its SHA256SUMS.txt, read from the release's page, or from
--sums (a file).
"""

import argparse
import datetime
import json
import pathlib
import re
import sys
import tempfile
import textwrap
import unittest
import urllib.request
import xml.etree.ElementTree as ET
from xml.sax.saxutils import escape

ROOT = pathlib.Path(__file__).resolve().parents[2]
REPO = "https://github.com/Riskraptor/dannexdownloadmanager"
SITE = "https://dannex.kavangi.co.ke"

NAME = "Dannex Download Manager"
# As Windows lists the installed app (tools/installer/mdm.iss, AppPublisher and AppId): the
# package managers tell by them whether it is installed, and in which version.
PUBLISHER = "Dannex Download Manager contributors"
PRODUCT_CODE = "{CF4A5FBF-E3D1-463D-9E89-4E26D222BC75}_is1"
COPYRIGHT = "Copyright (C) 2026 Riskraptor and contributors"
LICENSE = "GPL-3.0-or-later"

WINGET_ID = "Riskraptor.DannexDownloadManager"
# The manifest schema winget's documentation names today.
WINGET_SCHEMA = "1.28.0"
SCOOP_NAME = "dannex-download-manager"
CHOCO_ID = "dannex-download-manager"

SHORT = "Download manager for files, videos and torrents that takes over your browser's downloads."
DESCRIPTION = """\
Dannex Download Manager (DDM) downloads each file in several parts at once, pauses and resumes \
downloads (also after a restart or a lost connection), and sorts them into categories.

- Takes over downloads from Chrome, Edge, Brave, Firefox, Opera and Vivaldi with its browser extension.
- Downloads videos and sound from web pages, in the quality you pick.
- Downloads torrents and magnet links, and plays videos while they download.
- Has queues, a scheduler and speed limits.

Free and open source, without ads or accounts."""
TAGS = ["download-manager", "downloader", "download", "torrent", "video", "browser"]

# The largest checksum list read: a release has some twenty files.
MAX_SUMS = 64 * 1024


class Problem(Exception):
    """Why the files can't be made, in a sentence."""


def version_of(text):
    """A release's version, "2.5.0" or its tag "v2.5.0"."""
    version = text.removeprefix("v")
    if not re.fullmatch(r"\d{1,5}\.\d{1,5}\.\d{1,5}", version):
        raise Problem(f"{text!r} isn't a release's version (2.5.0)")
    return version


def read_sums(text):
    """SHA256SUMS.txt as {file name: SHA-256}."""
    sums = {}
    for line in text.splitlines():
        if not line.strip():
            continue
        m = re.fullmatch(r"([0-9a-fA-F]{64}) [ *]([\w.+-]+)", line.rstrip())
        if not m:
            raise Problem(f"not a line of SHA256SUMS.txt: {line[:80]!r}")
        if m[2] in sums:
            raise Problem(f"{m[2]} is listed twice")
        sums[m[2]] = m[1].lower()
    return sums


class Release:
    def __init__(self, version, sums, date):
        self.version = version_of(version)
        self.sums = sums
        self.date = date
        self.notes = f"{REPO}/releases/tag/v{self.version}"
        self.license = f"{REPO}/blob/v{self.version}/LICENSE"

    def file(self, kind):
        """The release's file of that kind ("setup.exe"): its address and SHA-256."""
        name = f"DannexDownloadManager-{self.version}-{kind}"
        if name not in self.sums:
            raise Problem(f"the release has no {name}")
        return f"{REPO}/releases/download/v{self.version}/{name}", self.sums[name]


# ---- winget ---------------------------------------------------------------------------------------


def yaml(value, indent=0):
    """The little YAML winget's manifests need: every text quoted, so none is read as a number."""
    pad = "  " * indent
    out = []
    for key, v in value.items():
        if isinstance(v, dict):
            out += [f"{pad}{key}:", yaml(v, indent + 1)]
        elif isinstance(v, list):
            out.append(f"{pad}{key}:")
            for item in v:
                if isinstance(item, dict):
                    lines = yaml(item, indent + 1).splitlines()
                    out += [f"{pad}- {lines[0].lstrip()}", *lines[1:]]
                else:
                    out.append(f"{pad}- {json.dumps(item, ensure_ascii=False)}")
        elif "\n" in v:
            out.append(f"{pad}{key}: |-")
            out += [f"{pad}  {line}".rstrip() for line in v.split("\n")]
        else:
            out.append(f"{pad}{key}: {json.dumps(v, ensure_ascii=False)}")
    return "\n".join(out)


def winget(rel):
    """winget-pkgs' three files, in the folder that repository keeps them in."""
    url, sha = rel.file("setup.exe")

    def installer(scope, switch):
        return {
            "Architecture": "x64",
            "Scope": scope,
            "InstallerUrl": url,
            "InstallerSha256": sha.upper(),
            "InstallerSwitches": {"Custom": switch},
        } | ({"ElevationRequirement": "elevatesSelf"} if scope == "machine" else {})

    def manifest(kind, fields):
        head = {"PackageIdentifier": WINGET_ID, "PackageVersion": rel.version}
        tail = {"ManifestType": kind, "ManifestVersion": WINGET_SCHEMA}
        schema = f"https://aka.ms/winget-manifest.{kind}.{WINGET_SCHEMA}.schema.json"
        text = yaml(head | fields | tail)
        return f"# yaml-language-server: $schema={schema}\n\n{text}\n"

    publisher, package = WINGET_ID.split(".")
    folder = f"winget/manifests/{publisher[0].lower()}/{publisher}/{package}/{rel.version}"
    return {
        f"{folder}/{WINGET_ID}.yaml": manifest("version", {"DefaultLocale": "en-US"}),
        f"{folder}/{WINGET_ID}.installer.yaml": manifest(
            "installer",
            {
                "Platform": ["Windows.Desktop"],
                "MinimumOSVersion": "10.0.0.0",
                "InstallerType": "inno",
                "InstallModes": ["interactive", "silent", "silentWithProgress"],
                "UpgradeBehavior": "install",
                "Protocols": ["magnet"],
                "FileExtensions": ["torrent"],
                "ProductCode": PRODUCT_CODE,
                "ReleaseDate": rel.date,
                "Installers": [
                    installer("user", "/CURRENTUSER"),
                    installer("machine", "/ALLUSERS"),
                ],
            },
        ),
        f"{folder}/{WINGET_ID}.locale.en-US.yaml": manifest(
            "defaultLocale",
            {
                "PackageLocale": "en-US",
                "Publisher": PUBLISHER,
                "PublisherUrl": SITE,
                "PublisherSupportUrl": f"{REPO}/issues",
                "PackageName": NAME,
                "PackageUrl": SITE,
                "License": LICENSE,
                "LicenseUrl": rel.license,
                "Copyright": COPYRIGHT,
                "ShortDescription": SHORT,
                "Description": DESCRIPTION,
                "Moniker": "dannex",
                "Tags": TAGS,
                "ReleaseNotesUrl": rel.notes,
            },
        ),
    }


# ---- Scoop ----------------------------------------------------------------------------------------


def scoop(rel):
    """Scoop's manifest, of the plain zip: the list and settings stay in the user's profile, as
    installed, and the browsers are told where DDM is (the portable copy can't be: it writes
    nothing outside its folder)."""
    url, sha = rel.file("x64.zip")
    host = "dannexdownloadmanager-nmhost.exe"

    def any_version(text):
        return text.replace(rel.version, "$version")

    folder = f"DannexDownloadManager-{rel.version}-x64"
    manifest = {
        "version": rel.version,
        "description": SHORT,
        "homepage": SITE,
        "license": LICENSE,
        "notes": [
            "Browser integration is set up for this user. Add DDM's extension to your browser:",
            "open DDM, then Options > General > Test browser integration...",
        ],
        "architecture": {"64bit": {"url": url, "hash": sha, "extract_dir": folder}},
        "post_install": f'& "$dir\\{host}" --register | Out-Null',
        "pre_uninstall": f'& "$dir\\{host}" --unregister | Out-Null',
        "bin": "dannexdownloadmanager-cli.exe",
        "shortcuts": [["dannexdownloadmanager.exe", NAME]],
        "checkver": {"github": REPO},
        "autoupdate": {
            "architecture": {"64bit": {"url": any_version(url), "extract_dir": any_version(folder)}},
            "hash": {"url": "$baseurl/SHA256SUMS.txt"},
        },
    }
    text = json.dumps(manifest, indent=4, ensure_ascii=False) + "\n"
    return {f"scoop/{SCOOP_NAME}.json": text}


# ---- Chocolatey -----------------------------------------------------------------------------------


def chocolatey(rel):
    """Chocolatey's package: its description and the script that runs the setup."""
    url, sha = rel.file("setup.exe")
    icon = "https://cdn.jsdelivr.net/gh/Riskraptor/dannexdownloadmanager"
    fields = {
        "id": CHOCO_ID,
        "version": rel.version,
        "packageSourceUrl": f"{REPO}/blob/main/tools/release/packages.py",
        "owners": "Riskraptor",
        "title": NAME,
        "authors": PUBLISHER,
        "projectUrl": SITE,
        "iconUrl": f"{icon}@v{rel.version}/crates/app/assets/icons/app/mdm-256.png",
        "copyright": COPYRIGHT,
        "licenseUrl": rel.license,
        "requireLicenseAcceptance": "false",
        "projectSourceUrl": REPO,
        "docsUrl": f"{SITE}/help/",
        "bugTrackerUrl": f"{REPO}/issues",
        "tags": " ".join(TAGS),
        "summary": SHORT,
        "description": DESCRIPTION,
        "releaseNotes": rel.notes,
    }
    metadata = "\n".join(f"    <{k}>{escape(v)}</{k}>" for k, v in fields.items())
    nuspec = f"""\
<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://schemas.microsoft.com/packaging/2015/06/nuspec.xsd">
  <metadata>
{metadata}
  </metadata>
  <files>
    <file src="tools\\**" target="tools" />
  </files>
</package>
"""
    # DDM updates itself: a copy newer than the package is left as it is, and one installed for
    # this user alone stays so.
    script = textwrap.dedent(f"""\
        $ErrorActionPreference = 'Stop'

        $installed = @(Get-UninstallRegistryKey -SoftwareName '{NAME}')
        $newest = $installed | ForEach-Object {{ [version]$_.DisplayVersion }} | Sort-Object | Select-Object -Last 1
        if ($newest -ge [version]'{rel.version}' -and -not $env:ChocolateyForce) {{
          Write-Host "{NAME} $newest is installed already."
          return
        }}
        $forMe = $installed | Where-Object {{ $_.PSPath -match 'HKEY_CURRENT_USER' }}
        $scope = if ($forMe) {{ '/CURRENTUSER' }} else {{ '/ALLUSERS' }}

        $packageArgs = @{{
          packageName    = $env:ChocolateyPackageName
          fileType       = 'exe'
          url64bit       = '{url}'
          checksum64     = '{sha}'
          checksumType64 = 'sha256'
          softwareName   = '{NAME}'
          silentArgs     = "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- $scope"
          validExitCodes = @(0)
        }}
        Install-ChocolateyPackage @packageArgs
        """)
    return {
        f"chocolatey/{CHOCO_ID}.nuspec": nuspec,
        "chocolatey/tools/chocolateyinstall.ps1": script,
    }


# ---- The command ----------------------------------------------------------------------------------


def files(rel):
    return winget(rel) | scoop(rel) | chocolatey(rel)


def write(out, made):
    for name, text in made.items():
        path = out / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8", newline="\n")


def published_sums(version):
    """The published release's checksum list and the day it was published."""
    address = f"{REPO}/releases/download/v{version}/SHA256SUMS.txt"
    try:
        with urllib.request.urlopen(address, timeout=30) as r:
            text = r.read(MAX_SUMS + 1)
            modified = r.headers.get("Last-Modified")
    except OSError as e:
        raise Problem(f"{address}: {e}") from e
    if len(text) > MAX_SUMS:
        raise Problem(f"{address} is too large to be a checksum list")
    day = None
    if modified:
        day = datetime.datetime.strptime(modified, "%a, %d %b %Y %H:%M:%S %Z").date().isoformat()
    return text.decode("ascii"), day


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("version", help="the published release, 2.5.0; or: test")
    parser.add_argument("--sums", type=pathlib.Path, help="its SHA256SUMS.txt (default: the published one)")
    parser.add_argument("--date", help="the day it was published, YYYY-MM-DD (default: the list's, else today)")
    parser.add_argument("--out", type=pathlib.Path, default=ROOT / "target" / "packages")
    args = parser.parse_args()
    try:
        version = version_of(args.version)
        if args.sums:
            text, day = args.sums.read_text("ascii"), None
        else:
            text, day = published_sums(version)
        date = args.date or day or datetime.date.today().isoformat()
        datetime.date.fromisoformat(date)
        made = files(Release(version, read_sums(text), date))
    except (Problem, OSError, ValueError) as e:
        sys.exit(f"packages: {e}")
    write(args.out, made)
    for name in made:
        print(args.out / name)


# ---- Tests ----------------------------------------------------------------------------------------

SETUP, ZIP = "a" * 64, "B" * 64
SUMS = f"""\
{'c' * 64}  DannexDownloadManager-2.5.0-linux-x86_64.AppImage
{SETUP}  DannexDownloadManager-2.5.0-setup.exe
{'d' * 64}  DannexDownloadManager-2.5.0-x64-update.zip
{ZIP}  DannexDownloadManager-2.5.0-x64.zip
"""


class Tests(unittest.TestCase):
    def setUp(self):
        self.rel = Release("v2.5.0", read_sums(SUMS), "2026-12-20")
        self.made = files(self.rel)

    def named(self, end):
        return next(t for n, t in self.made.items() if n.endswith(end))

    def test_the_list_is_read_whole_or_refused(self):
        self.assertEqual(len(read_sums(SUMS)), 4)
        self.assertEqual(read_sums(SUMS)["DannexDownloadManager-2.5.0-x64.zip"], "b" * 64)
        for bad in ("<html>Not found</html>", SUMS + "abc  x.exe", SUMS + SUMS.splitlines()[0]):
            with self.assertRaises(Problem):
                read_sums(bad)

    def test_only_a_releases_version(self):
        for bad in ("", "2.5", "latest", "2.5.0-rc1", "2.5.0/../x"):
            with self.assertRaises(Problem):
                version_of(bad)

    def test_a_missing_file_stops_it(self):
        sums = {n: s for n, s in self.rel.sums.items() if not n.endswith("-setup.exe")}
        with self.assertRaisesRegex(Problem, "setup.exe"):
            files(Release("2.5.0", sums, "2026-12-20"))

    def test_winget(self):
        folder = "winget/manifests/r/Riskraptor/DannexDownloadManager/2.5.0/"
        ours = [n for n in self.made if n.startswith("winget/")]
        self.assertEqual(len(ours), 3)
        self.assertTrue(all(n.startswith(folder) for n in ours), ours)
        text = self.named(".installer.yaml")
        address = f"{REPO}/releases/download/v2.5.0/DannexDownloadManager-2.5.0-setup.exe"
        self.assertEqual(text.count(f'InstallerUrl: "{address}"'), 2)
        self.assertEqual(text.count(f'InstallerSha256: "{"A" * 64}"'), 2)
        self.assertIn(
            '- Architecture: "x64"\n  Scope: "machine"\n', text, "a list of mappings, its lines in step"
        )
        self.assertIn('  InstallerSwitches:\n    Custom: "/ALLUSERS"\n', text)
        self.assertIn('ReleaseDate: "2026-12-20"', text)
        for name in ours:
            self.assertIn('PackageVersion: "2.5.0"', self.made[name])
            self.assertIn(f'ManifestVersion: "{WINGET_SCHEMA}"', self.made[name])
        locale = self.named(".locale.en-US.yaml")
        self.assertIn("Description: |-\n  Dannex Download Manager (DDM)", locale)
        self.assertLessEqual(len(SHORT), 256)

    def test_scoop(self):
        manifest = json.loads(self.named("scoop/dannex-download-manager.json"))
        now = manifest["architecture"]["64bit"]
        self.assertEqual(now["hash"], "b" * 64)
        self.assertTrue(now["url"].endswith("/v2.5.0/DannexDownloadManager-2.5.0-x64.zip"))
        later = manifest["autoupdate"]["architecture"]["64bit"]
        for key in ("url", "extract_dir"):
            self.assertNotIn("2.5.0", later[key])
            self.assertEqual(later[key].replace("$version", "2.5.0"), now[key])
        self.assertIn("--register", manifest["post_install"])
        self.assertIn("--unregister", manifest["pre_uninstall"])

    def test_chocolatey(self):
        root = ET.fromstring(self.named(".nuspec").encode())
        ns = {"n": "http://schemas.microsoft.com/packaging/2015/06/nuspec.xsd"}
        field = lambda k: root.findtext(f"n:metadata/n:{k}", namespaces=ns)
        self.assertEqual(field("version"), "2.5.0")
        self.assertEqual(field("id"), field("id").lower())
        # Its rules: a description of 30 to 4,000 characters, tags without commas, no address.
        self.assertTrue(30 <= len(field("description")) <= 4000)
        self.assertNotIn(",", field("tags"))
        self.assertNotIn("@", self.named(".nuspec").replace("dannexdownloadmanager@v2.5.0", ""))
        script = self.named("chocolateyinstall.ps1")
        self.assertIn(f"checksum64     = '{'a' * 64}'", script)
        self.assertIn("[version]'2.5.0'", script)

    def test_the_names_are_the_setups(self):
        iss = (ROOT / "tools/installer/mdm.iss").read_text("utf-8")
        self.assertIn(f"AppPublisher={PUBLISHER}", iss)
        self.assertIn(f'AppIdValue "{{{PRODUCT_CODE.removesuffix("_is1")}"', iss)
        self.assertIn(f'#define AppName "{NAME}"', iss)
        build = (ROOT / "tools/installer/build.ps1").read_text("utf-8")
        self.assertIn('New-Zip "DannexDownloadManager-$version-x64" $false $true', build)
        self.assertTrue((ROOT / "crates/app/assets/icons/app/mdm-256.png").is_file())

    def test_the_software_centres_page(self):
        """Linux: the software centres' file reads, is installed under its own name by every
        package, and leads to the desktop entry they install."""
        page = ET.parse(ROOT / "tools/installer/metainfo.xml").getroot()
        script = (ROOT / "tools/installer/build-linux.sh").read_text("utf-8")
        app_id = page.findtext("id")
        installed = f"usr/share/metainfo/{app_id}.metainfo.xml"
        self.assertIn(f'metainfo="$tree/{installed}"', script)
        self.assertIn(f"\n/{installed}\n", script)  # the .rpm's list of files
        entry = page.findtext("launchable")
        self.assertIn(f'cat > "$tree/usr/share/applications/{entry}"', script)
        release = page.find("releases/release")
        self.assertEqual((release.get("version"), release.get("date")), ("@VERSION@", "@DATE@"))
        self.assertLessEqual(len(page.findtext("summary")), 60)
        for image in page.iter("image"):
            screen = image.text.removeprefix("https://dannex.kavangi.co.ke/")
            self.assertTrue((ROOT / "website" / screen).is_file(), image.text)

    def test_no_helper_is_named(self):
        for name, text in self.made.items():
            for helper in ("yt-dlp", "gallery-dl", "ffmpeg", "mpv"):
                self.assertNotIn(helper, text.lower(), name)

    def test_written_with_plain_line_ends(self):
        with tempfile.TemporaryDirectory() as d:
            write(pathlib.Path(d), self.made)
            for name in self.made:
                self.assertNotIn(b"\r", (pathlib.Path(d) / name).read_bytes(), name)


if __name__ == "__main__":
    if sys.argv[1:2] == ["test"]:
        unittest.main(argv=sys.argv[:1])
    main()
