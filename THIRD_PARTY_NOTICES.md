# Third-party notices

PortConduit itself is dual-licensed under MIT OR Apache-2.0 (`LICENSE`).
Third-party components and optional downloaded open-source runtime bundles keep
their own licenses and copyright notices. PortConduit's MIT/Apache-2.0 license
does not replace upstream terms.

## Optional downloaded open-source runtime (`script/install_runtime.sh`)

When `script/install_runtime.sh` downloads the open-source `cellar-wine-11.0-cx26`
runtime archive from the [PortCellar](https://github.com/dotcom07/PortCellar)
release, the following upstream licenses and corresponding-source obligations
apply:

| Component | License | Upstream source |
| --- | --- | --- |
| CodeWeavers LGPL Wine (`crossover-sources-26.3.0.tar.gz`, WineCX runtime) | LGPL-2.1-or-later | <https://www.codeweavers.com/crossover/source> |
| Selected native support libraries (`Gcenx/macOS_Wine_builds` 11.0_1) | Mixed (`LGPL-2.1-or-later`, `LGPL-3.0-or-later`, `Apache-2.0`, `FTL`, `Libpng`, `Zlib`, `MIT`, `BSD`) | <https://github.com/Gcenx/macOS_Wine_builds> |
| MoltenVK | Apache-2.0 | <https://github.com/KhronosGroup/MoltenVK> |
| vkd3d (`1.18`) | LGPL-2.1-or-later | <https://www.codeweavers.com/crossover/source> / <https://gitlab.winehq.org/wine/vkd3d> |
| Liberation Fonts (`2.1.5`) | OFL-1.1 | <https://github.com/liberationfonts/liberation-fonts> |
| GStreamer (`1.28.1`) | LGPL-2.1-or-later | <https://gstreamer.freedesktop.org/> |
| SDL2 | Zlib | <https://www.libsdl.org/> |
| Wine Mono (`10.4.1`) | MIT / GPL / LGPL | <https://github.com/wine-mono/wine-mono/releases/tag/wine-mono-10.4.1> |
| Wine Gecko (`2.47.4`) | MPL-2.0 / LGPL-2.1-or-later | <https://dl.winehq.org/wine/wine-gecko/2.47.4/> |

The corresponding source companion archive (`cellar-wine-11.0-cx26-source-companion.tar.xz`)
is published alongside the runtime release in `dotcom07/PortCellar`.

## Optional external PDF engine (Ghostscript `gs`)

PortConduit's virtual PDF printer (`print-sink --mode pdf`) and macOS 14+ CUPS
forwarding (`print-sink --mode cups`) invoke **Artifex Ghostscript (`gs`)** as a
separate external subprocess (not statically or dynamically linked into
PortConduit). Ghostscript is licensed under **AGPL-3.0-only**
(<https://github.com/ArtifexSoftware/ghostpdl-downloads>). Users may install it
via `portconduit runtime install-pdf` (using Homebrew or a standalone archive
built by `.github/workflows/build-ghostscript.yml`) or the standalone macOS
`.pkg` distribution at <https://pages.uoregon.edu/koch/>.

## External Windows installers and runtimes

Users download vendor-distributed Windows installers (such as DigitalZone
`ICT_REPORTX_SETUP.exe`) directly from their own portal and pass the local file
to `portconduit setup`. PortConduit never bundles, redistributes, or hotlinks
third-party vendor `.exe` installers, personal certificates, or proprietary
CrossOver binaries. Module setup steps may fetch official Microsoft Visual C++
redistributable packages into ignored local state directories when declared in
`module.toml`.
