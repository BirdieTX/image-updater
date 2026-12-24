# Image Updater

A small, single-purpose application to update image-based  Linux
systems.

<table>
  <tr>
    <td><img src="docs/screenshots/launch.png" alt="Launch screen" width="400"></td>
    <td><img src="docs/screenshots/downloading.png" alt="Downloading an update" width="400"></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/restart.png" alt="Update ready" width="400"></td>
    <td><img src="docs/screenshots/noupdate.png" alt="System up to date" width="400"></td>
  </tr>
</table>

## Packages

| Package                  | Frontend          | Update command       |
|--------------------------|-------------------|----------------------|
| `image-updater`          | GTK (libadwaita)  | `rpm-ostree upgrade` |
| `image-updater-qt`       | Qt (QML)          | `rpm-ostree upgrade` |
| `bootc-updater`    | GTK (libadwaita)  | `bootc upgrade`      |
| `bootc-updater-qt` | Qt (QML)          | `bootc upgrade`      |

All four need `image-updater-common` (installed automatically). It has the
helper program, the polkit policy, and the settings and hook directories.

For Fedora Atomic images, use the rpm-ostree packages. Use the bootc packages
for images that do not have rpm-ostree.

## Install from COPR

```sh
sudo dnf copr enable birdietx/image-updater
```

On an atomic system, add the repository file and layer the package:

```sh
curl -fsSL https://copr.fedorainfracloud.org/coprs/birdietx/image-updater/repo/fedora-$(rpm -E %fedora)/birdietx-image-updater-fedora-$(rpm -E %fedora).repo \
  | sudo tee /etc/yum.repos.d/birdietx-image-updater.repo
rpm-ostree install image-updater
```

In a BlueBuild recipe:

```yaml
- type: dnf
  repos:
    copr:
      - birdietx/image-updater
  install:
    packages:
      - image-updater
```

## Settings

Settings files use `key = value`. Files are read in this order; later values win:

1. `/usr/lib/image-updater/conf.d/*.conf` (packages and image makers)
2. `/etc/image-updater/conf.d/*.conf` (administrators)
3. `/etc/image-updater/image-updater.conf` (administrators)

| Key       | Values                              | Default                         |
|-----------|-------------------------------------|---------------------------------|
| `backend` | `auto`, `rpm-ostree`, `bootc`       | `auto` (bootc packages: `bootc`) |
| `title`   | any text                            | `<os-release NAME> Updates`     |

Example for an image: `/usr/lib/image-updater/conf.d/60-bluebuild.conf`

```
title = Bluebuild Updates
```

## Pre-update hooks

Hooks run before the update. If a hook fails, the update does not start.
See [docs/HOOKS.md](docs/HOOKS.md).

## How it works

```
GTK or Qt frontend
  └─ image-updater-helper --backend rpm-ostree       (as the user)
  └─ pkexec image-updater-helper --backend bootc     (as root)
        1. pre-update hooks
        2. rpm-ostree upgrade | bootc upgrade
        3. rpm-ostree status --json | bootc status --format=json
        4. prints "image-updater-result: staged|up-to-date|failed|hook-failed"
```

The helper also works from a terminal:

```sh
/usr/libexec/image-updater/image-updater-helper --backend rpm-ostree
```

## Build

Fedora:

```sh
sudo dnf install cargo gcc-c++ gtk4-devel libadwaita-devel qt6-qtbase-devel qt6-qtdeclarative-devel
cargo build --release
```

Development run (uses the helper from the build directory):

```sh
IMAGE_UPDATER_HELPER=$PWD/target/release/image-updater-helper target/release/image-updater
```

RPM:

```sh
packaging/make-sources.sh ~/rpmbuild/SOURCES
rpmbuild -ba packaging/image-updater.spec
```

## AI assistance

Parts of this project were written with the help of Claude, an AI assistant
from Anthropic. This includes code, packaging files, and documentation.

**I review all AI-assisted changes before I merge them.** I also test the
changes before each release, and I am responsible for this project. If you
find a problem, please open an issue.