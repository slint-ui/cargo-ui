"""Build Cargo UI and assemble an installable package on the current system."""

import argparse
import json
import os
from pathlib import Path
import platform
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib

PACKAGING = Path(__file__).resolve().parent
PROJECT = PACKAGING.parent
with (PROJECT / "Cargo.toml").open("rb") as manifest:
    METADATA = tomllib.load(manifest)["package"]
NAME = METADATA["name"]
VERSION = METADATA["version"]
TITLE = "Cargo UI"
APP_ID = "dev.slint.CargoUI"
LOGO = PROJECT / "ui/icons/cargo-ui-logo-def.svg"
ARCH = {"AMD64": "x86_64", "arm64": "aarch64"}.get(platform.machine(), platform.machine())
SYSTEM = platform.system()
FORMATS = {
    "deb": ("Linux", ("dpkg-deb", "dpkg-shlibdeps", "dpkg")),
    "rpm": ("Linux", ("rpmbuild",)),
    "arch": ("Linux", ("makepkg",)),
    "dmg": ("Darwin", ("iconutil", "codesign", "hdiutil")),
    "nsis": ("Windows", ("makensis",)),
    "freebsd": ("FreeBSD", ("pkg",)),
}


def run(*command, **kwargs):
    return subprocess.run(command, check=True, **kwargs)


def output(*command, **kwargs):
    return run(*command, stdout=subprocess.PIPE, text=True, **kwargs).stdout.strip()


def install(source, destination, executable=False):
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, destination)
    destination.chmod(0o755 if executable else 0o644)


def auto_format():
    if SYSTEM == "Linux":
        os_release = platform.freedesktop_os_release()
        family = set([os_release["ID"], *os_release.get("ID_LIKE", "").split()])
        for names, fmt in (({"arch", "manjaro"}, "arch"), ({"debian", "ubuntu"}, "deb"),
                           ({"fedora", "rhel", "suse", "opensuse"}, "rpm")):
            if family & names:
                return fmt
        raise ValueError("Unknown Linux distribution. Choose --format deb, rpm or arch.")
    return {"Darwin": "dmg", "Windows": "nsis", "FreeBSD": "freebsd"}.get(SYSTEM)


def tool(name):
    found = shutil.which(name)
    if found:
        return found
    if name == "makensis":
        for key in ("ProgramFiles(x86)", "ProgramFiles"):
            directory = os.environ.get(key)
            if directory and (path := Path(directory) / "NSIS/makensis.exe").is_file():
                return path
    raise ValueError(f"{name} must be installed before packaging.")


def build():
    print(f"Building {TITLE} {VERSION} for {SYSTEM} ({ARCH})", flush=True)
    command = ["cargo", "build", "--release", "--locked", "--bin", NAME,
               "--message-format=json-render-diagnostics"]
    # The VM needs smaller individual code generation units during a release build.
    env = os.environ.copy()
    if SYSTEM == "FreeBSD":
        env.setdefault("CARGO_PROFILE_RELEASE_LTO", "thin")
        env.setdefault("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "8")
    if SYSTEM == "Windows":
        env.setdefault("RUSTFLAGS", "-C target-feature=+crt-static")
    artifacts = {}
    binary = package_id = None
    with subprocess.Popen(command, stdout=subprocess.PIPE, text=True, env=env) as cargo:
        for line in cargo.stdout:
            message = json.loads(line)
            if message["reason"] == "build-script-executed":
                artifacts[message["package_id"]] = Path(message["out_dir"])
            if message["reason"] == "compiler-artifact" and message.get("executable"):
                if message["target"]["name"] == NAME and "bin" in message["target"]["kind"]:
                    package_id, binary = message["package_id"], Path(message["executable"])
        if cargo.wait():
            raise subprocess.CalledProcessError(cargo.returncode, command)
    if binary is None:
        raise ValueError("Cargo did not report the built executable.")
    return binary, artifacts[package_id]


def collect_licenses(directory):
    directory.mkdir()
    for source in PROJECT.glob("LICENSE-*"):
        install(source, directory / source.name)
    for source, name in (("OFL.txt", "Inter-OFL.txt"), ("IBMPlexMono-OFL.txt", "IBMPlexMono-OFL.txt")):
        install(PROJECT / "ui/fonts" / source, directory / name)
    host = re.search(r"^host: (.+)$", output("rustc", "-vV"), re.MULTILINE).group(1)
    run("cargo", "about", "generate", "--locked", "--target", host, "about.hbs",
        "-o", directory / "index.html")


def stage_unix(prefix, binary, licenses, docdir=None):
    install(binary, prefix / "bin" / NAME, executable=True)
    for kind, directory in (("desktop", "applications"), ("metainfo.xml", "metainfo")):
        filename = f"{APP_ID}.{kind}"
        install(PACKAGING / "linux" / filename, prefix / "share" / directory / filename)
    install(LOGO, prefix / "share/icons/hicolor/scalable/apps" / f"{APP_ID}.svg")
    shutil.copytree(licenses, docdir or prefix / "share/licenses" / NAME)


def deb(work, binary, assets, licenses, dest):
    tree = work / "tree"
    stage_unix(tree / "usr", binary, licenses, tree / "usr/share/doc" / NAME)
    arch = output("dpkg", "--print-architecture")
    maintainer = METADATA["authors"][0]
    control = work / "debian/control"
    control.parent.mkdir()
    control.write_text(f"Source: {NAME}\nMaintainer: {maintainer}\nSection: devel\n"
                       f"Priority: optional\n\nPackage: {NAME}\nArchitecture: any\n"
                       f"Description: {METADATA['description']}\n", encoding="utf-8")
    shlibs = output("dpkg-shlibdeps", "-O", "-e", tree / "usr/bin" / NAME, cwd=work)
    libraries = shlibs.removeprefix("shlibs:Depends=")
    gui = "libwayland-client0, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libxcursor1, libxi6, libxrandr2, libxcb1, hicolor-icon-theme"
    dependencies = ", ".join(filter(None, (libraries, gui)))
    control = tree / "DEBIAN/control"
    control.parent.mkdir()
    control.write_text(
        f"Package: {NAME}\nVersion: {VERSION}-1\nArchitecture: {arch}\n"
        f"Maintainer: {maintainer}\nSection: devel\nPriority: optional\n"
        f"Depends: {dependencies}\nRecommends: xdg-desktop-portal, cargo\n"
        f"Homepage: {METADATA['repository']}\nDescription: {METADATA['description']}\n",
        encoding="utf-8",
    )
    (tree / "usr/share/doc" / NAME / "copyright").write_text(
        f"Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/\n"
        f"Upstream-Name: {TITLE}\nSource: {METADATA['repository']}\n\n"
        "Files: *\nCopyright: Slint Developers\nLicense: GPL-3.0-only\n"
        " See /usr/share/common-licenses/GPL-3 for the complete license text.\n",
        encoding="utf-8",
    )
    run("dpkg-deb", "--root-owner-group", "--build", tree, dest / f"{NAME}_{VERSION}-1_{arch}.deb")


def rpm(work, binary, assets, licenses, dest):
    stage_unix(work / "SOURCES/tree/usr", binary, licenses)
    spec = (PACKAGING / "linux/cargo-ui.spec").read_text(encoding="utf-8")
    specfile = work / "cargo-ui.spec"
    specfile.write_text(spec.replace("@VERSION@", VERSION), encoding="utf-8")
    run("rpmbuild", "-bb", "--define", f"_topdir {work}", specfile)
    shutil.copy2(only(work.glob("RPMS/*/*.rpm")), dest)


def arch(work, binary, assets, licenses, dest):
    stage_unix(work / "tree/usr", binary, licenses)
    recipe = (PACKAGING / "linux/PKGBUILD").read_text(encoding="utf-8")
    (work / "PKGBUILD").write_text(recipe.replace("@VERSION@", VERSION.replace("-", "_"))
                                 .replace("@ARCH@", ARCH), encoding="utf-8")
    env = {**os.environ, "PKGDEST": str(work), "PKGEXT": ".pkg.tar.zst"}
    run("makepkg", "--nodeps", "--noconfirm", cwd=work, env=env)
    shutil.copy2(only(work.glob("*.pkg.tar.zst")), dest)


def freebsd(work, binary, assets, licenses, dest):
    prefix = "/usr/local"
    tree = work / "tree"
    stage_unix(tree / prefix.lstrip("/"), binary, licenses)
    dependencies = {}
    for package in ("fontconfig", "libxkbcommon", "wayland", "libX11", "libXcursor",
                    "libXi", "libXrandr", "libxcb", "hicolor-icon-theme"):
        name, origin, version = output("pkg", "query", "%n %o %v", package).split()
        dependencies[name] = {"origin": origin, "version": version}
    metadata = {
        "name": NAME, "version": VERSION, "origin": f"devel/{NAME}",
        "comment": METADATA["description"], "desc": METADATA["description"],
        "maintainer": METADATA["authors"][0].split("<")[-1].rstrip(">"),
        "www": METADATA["repository"], "prefix": prefix, "categories": ["devel"],
        "licenselogic": "single", "licenses": [METADATA["license"]], "deps": dependencies,
        "files": {f"/{path.relative_to(tree).as_posix()}": "-" for path in tree.rglob("*")
                  if path.is_file()},
    }
    manifest = work / "manifest.json"
    manifest.write_text(json.dumps(metadata), encoding="utf-8")
    run("pkg", "create", "-M", manifest, "-r", tree, "-o", work)
    release = platform.release().split("-")[0].split(".")[0]
    shutil.copy2(only(work.glob(f"{NAME}-*.pkg")), dest / f"{NAME}-{VERSION}-freebsd{release}-{ARCH}.pkg")


def dmg(work, binary, assets, licenses, dest):
    volume = work / "volume"
    app = volume / f"{TITLE}.app"
    contents = app / "Contents"
    resources = contents / "Resources"
    install(binary, contents / "MacOS" / NAME, executable=True)
    shutil.copytree(licenses, resources / "Licenses")
    run("iconutil", "-c", "icns", assets / f"{TITLE}.iconset", "-o", resources / f"{NAME}.icns")
    with (contents / "Info.plist").open("wb") as file:
        plistlib.dump({
            "CFBundleIdentifier": APP_ID, "CFBundleName": TITLE, "CFBundleDisplayName": TITLE,
            "CFBundleExecutable": NAME, "CFBundleIconFile": f"{NAME}.icns",
            "CFBundleShortVersionString": VERSION.split("-")[0],
            "CFBundleVersion": VERSION.split("-")[0], "CFBundlePackageType": "APPL",
            "LSApplicationCategoryType": "public.app-category.developer-tools",
            "NSHighResolutionCapable": True,
        }, file)
    run("codesign", "--force", "--sign", "-", app)
    run("codesign", "--verify", app)
    (volume / "Applications").symlink_to("/Applications", target_is_directory=True)
    image = dest / f"{NAME}-{VERSION}-macos-{ARCH}.dmg"
    run("hdiutil", "create", "-ov", "-volname", TITLE, "-srcfolder", volume, "-format", "UDZO", image)


def nsis(work, binary, assets, licenses, dest):
    if ARCH != "x86_64":
        raise ValueError(f"The Windows installer currently supports x86_64, got {ARCH}.")
    staged = work / "windows"
    install(binary, staged / f"{NAME}.exe")
    install(assets / f"{NAME}.ico", staged / f"{NAME}.ico")
    shutil.copytree(licenses, staged / "licenses")
    script = PACKAGING / "windows/installer.nsi"
    installer = f"{NAME}-{VERSION}-windows-{ARCH}-setup.exe"
    run(tool("makensis"), f"/DINPUT={staged}", f"/DVERSION={VERSION}",
        f"/DPRODUCT_VERSION={VERSION.split('-')[0]}.0", f"/DOUTPUT={staged / installer}", script)
    shutil.copy2(staged / installer, dest)


def only(files):
    paths = list(files)
    if len(paths) != 1:
        raise ValueError(f"Expected one package, found {len(paths)}")
    return paths[0]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--format", choices=FORMATS, help="Defaults to the native format for this host.")
    parser.add_argument("--out-dir", type=Path, default=PROJECT / "dist")
    args = parser.parse_args()
    dest = args.out_dir.resolve()
    fmt = args.format or auto_format()
    if fmt is None or FORMATS[fmt][0] != SYSTEM:
        raise ValueError(f"Packaging format {fmt!r} is unavailable on {SYSTEM}.")
    for name in ("cargo", "cargo-about", *FORMATS[fmt][1]):
        tool(name)
    if fmt == "arch" and os.geteuid() == 0:
        raise ValueError("makepkg requires an unprivileged user.")
    os.chdir(PROJECT)
    binary, assets = build()
    dest.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="cargo-ui-dist-") as directory:
        work = Path(directory)
        licenses = work / "licenses"
        collect_licenses(licenses)
        builders = {"deb": deb, "rpm": rpm, "arch": arch, "dmg": dmg, "nsis": nsis, "freebsd": freebsd}
        builders[fmt](work, binary, assets, licenses, dest)
    print(f"Packages available in {dest}")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        sys.exit(f"Packaging failed: {error}")
